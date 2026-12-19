/* The Hybrid plugin ABI 1.3, generated from hybrid-abi. Do not edit. */
/* SPDX-License-Identifier: Apache-2.0 */
#ifndef HYBRID_H
#define HYBRID_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct HybridContext HybridContext;
typedef struct HybridStr HybridStr;
typedef struct HybridBytes HybridBytes;
typedef struct HybridStrBuf HybridStrBuf;
typedef struct HybridUuid HybridUuid;
typedef struct HybridBlockPos HybridBlockPos;
typedef struct HybridVec3 HybridVec3;
typedef struct HybridBlockBox HybridBlockBox;
typedef struct HybridAabb HybridAabb;
typedef struct HybridEventHeader HybridEventHeader;
typedef struct HybridByteSink HybridByteSink;
typedef struct HybridWorldHandle HybridWorldHandle;
typedef struct HybridText HybridText;
typedef struct HybridLocation HybridLocation;
typedef struct HybridValue HybridValue;
typedef struct HybridOwner HybridOwner;
typedef struct HybridDataValue HybridDataValue;
typedef struct HybridTextOut HybridTextOut;
typedef struct HybridItemsOut HybridItemsOut;
typedef struct HybridPluginInfo HybridPluginInfo;
typedef struct HybridHostRoot HybridHostRoot;
typedef struct HybridPluginEntry HybridPluginEntry;
typedef struct HybridServiceInfo HybridServiceInfo;
typedef struct HybridRegistryModifierSpec HybridRegistryModifierSpec;
typedef struct HybridEntityTypeInfo HybridEntityTypeInfo;
typedef struct HybridAttributeInfo HybridAttributeInfo;
typedef struct HybridBlockTypeInfo HybridBlockTypeInfo;
typedef struct HybridItemTypeInfo HybridItemTypeInfo;
typedef struct HybridGameInfo HybridGameInfo;
typedef struct HybridBlockStateInfo HybridBlockStateInfo;
typedef struct HybridSubscribeSpec HybridSubscribeSpec;
typedef struct HybridCustomEvent HybridCustomEvent;
typedef struct HybridPlayerJoinEvent HybridPlayerJoinEvent;
typedef struct HybridLoginEvent HybridLoginEvent;
typedef struct HybridPlayerTextEvent HybridPlayerTextEvent;
typedef struct HybridPlayerMove HybridPlayerMove;
typedef struct HybridPlayersMovedEvent HybridPlayersMovedEvent;
typedef struct HybridPlayerMoveEvent HybridPlayerMoveEvent;
typedef struct HybridPlayerTeleportEvent HybridPlayerTeleportEvent;
typedef struct HybridInteractEvent HybridInteractEvent;
typedef struct HybridInteractEntityEvent HybridInteractEntityEvent;
typedef struct HybridPlayerItemEvent HybridPlayerItemEvent;
typedef struct HybridPlayerToggleEvent HybridPlayerToggleEvent;
typedef struct HybridItemHeldEvent HybridItemHeldEvent;
typedef struct HybridKickEvent HybridKickEvent;
typedef struct HybridStatisticEvent HybridStatisticEvent;
typedef struct HybridResourcePackEvent HybridResourcePackEvent;
typedef struct HybridSwapHandsEvent HybridSwapHandsEvent;
typedef struct HybridExpChangeEvent HybridExpChangeEvent;
typedef struct HybridLaunchProjectileEvent HybridLaunchProjectileEvent;
typedef struct HybridFishEvent HybridFishEvent;
typedef struct HybridPlayerBlockEvent HybridPlayerBlockEvent;
typedef struct HybridPlayerDeathEvent HybridPlayerDeathEvent;
typedef struct HybridPlayerWorldEvent HybridPlayerWorldEvent;
typedef struct HybridGameModeEvent HybridGameModeEvent;
typedef struct HybridAdvancementEvent HybridAdvancementEvent;
typedef struct HybridPluginMessageEvent HybridPluginMessageEvent;
typedef struct HybridCustomClickEvent HybridCustomClickEvent;
typedef struct HybridFoodLevelEvent HybridFoodLevelEvent;
typedef struct HybridBucketEvent HybridBucketEvent;
typedef struct HybridLocaleChangeEvent HybridLocaleChangeEvent;
typedef struct HybridPickupArrowEvent HybridPickupArrowEvent;
typedef struct HybridEggThrowEvent HybridEggThrowEvent;
typedef struct HybridRecipeBookClickEvent HybridRecipeBookClickEvent;
typedef struct HybridAdvancementCriterionEvent HybridAdvancementCriterionEvent;
typedef struct HybridTabCompleteEvent HybridTabCompleteEvent;
typedef struct HybridEditBookEvent HybridEditBookEvent;
typedef struct HybridHarvestBlockEvent HybridHarvestBlockEvent;
typedef struct HybridItemFrameChangeEvent HybridItemFrameChangeEvent;
typedef struct HybridCookieEvent HybridCookieEvent;
typedef struct HybridPermissionsEvent HybridPermissionsEvent;
typedef struct HybridPickItemEvent HybridPickItemEvent;
typedef struct HybridSuggestionEntry HybridSuggestionEntry;
typedef struct HybridAsyncPlayerSendSuggestionsEvent HybridAsyncPlayerSendSuggestionsEvent;
typedef struct HybridPlayerFlowerPotManipulateEvent HybridPlayerFlowerPotManipulateEvent;
typedef struct HybridEntityDamageEvent HybridEntityDamageEvent;
typedef struct HybridEntityDeathEvent HybridEntityDeathEvent;
typedef struct HybridEntitySpawnEvent HybridEntitySpawnEvent;
typedef struct HybridEntityDropsEvent HybridEntityDropsEvent;
typedef struct HybridEntityTargetEvent HybridEntityTargetEvent;
typedef struct HybridExplodeEvent HybridExplodeEvent;
typedef struct HybridPickupEvent HybridPickupEvent;
typedef struct HybridTameEvent HybridTameEvent;
typedef struct HybridBreedEvent HybridBreedEvent;
typedef struct HybridPortalEvent HybridPortalEvent;
typedef struct HybridTransformEvent HybridTransformEvent;
typedef struct HybridEntityEvent HybridEntityEvent;
typedef struct HybridSheepDyeEvent HybridSheepDyeEvent;
typedef struct HybridEntityDropItemEvent HybridEntityDropItemEvent;
typedef struct HybridAttributeChangeEvent HybridAttributeChangeEvent;
typedef struct HybridProjectileLaunchEvent HybridProjectileLaunchEvent;
typedef struct HybridProjectileHitEvent HybridProjectileHitEvent;
typedef struct HybridVehicleEvent HybridVehicleEvent;
typedef struct HybridRegainHealthEvent HybridRegainHealthEvent;
typedef struct HybridCombustEvent HybridCombustEvent;
typedef struct HybridShootBowEvent HybridShootBowEvent;
typedef struct HybridChangeBlockEvent HybridChangeBlockEvent;
typedef struct HybridPotionSplashEvent HybridPotionSplashEvent;
typedef struct HybridEquipmentChange HybridEquipmentChange;
typedef struct HybridEquipmentChangeEvent HybridEquipmentChangeEvent;
typedef struct HybridExhaustionEvent HybridExhaustionEvent;
typedef struct HybridItemDamageEvent HybridItemDamageEvent;
typedef struct HybridEntityItemEvent HybridEntityItemEvent;
typedef struct HybridItemMendEvent HybridItemMendEvent;
typedef struct HybridLevelChangeEvent HybridLevelChangeEvent;
typedef struct HybridEntityToggleEvent HybridEntityToggleEvent;
typedef struct HybridMergeEvent HybridMergeEvent;
typedef struct HybridPreSpawnEvent HybridPreSpawnEvent;
typedef struct HybridPotionEffectEvent HybridPotionEffectEvent;
typedef struct HybridActionEvent HybridActionEvent;
typedef struct HybridBlockDropEvent HybridBlockDropEvent;
typedef struct HybridBlockChangeEvent HybridBlockChangeEvent;
typedef struct HybridFluidFlowEvent HybridFluidFlowEvent;
typedef struct HybridIgniteEvent HybridIgniteEvent;
typedef struct HybridStructureGrowEvent HybridStructureGrowEvent;
typedef struct HybridPistonEvent HybridPistonEvent;
typedef struct HybridSignChangeEvent HybridSignChangeEvent;
typedef struct HybridDispenseEvent HybridDispenseEvent;
typedef struct HybridRedstoneEvent HybridRedstoneEvent;
typedef struct HybridNotePlayEvent HybridNotePlayEvent;
typedef struct HybridBellRingEvent HybridBellRingEvent;
typedef struct HybridBellResonateEvent HybridBellResonateEvent;
typedef struct HybridTntPrimeEvent HybridTntPrimeEvent;
typedef struct HybridSpongeAbsorbEvent HybridSpongeAbsorbEvent;
typedef struct HybridCauldronEvent HybridCauldronEvent;
typedef struct HybridPhysicsEvent HybridPhysicsEvent;
typedef struct HybridPhysicsBatchEvent HybridPhysicsBatchEvent;
typedef struct HybridPhysicsEntry HybridPhysicsEntry;
typedef struct HybridBlockDamageEvent HybridBlockDamageEvent;
typedef struct HybridCanBuildEvent HybridCanBuildEvent;
typedef struct HybridDispenseEntityEvent HybridDispenseEntityEvent;
typedef struct HybridLootEvent HybridLootEvent;
typedef struct HybridGameSignalEvent HybridGameSignalEvent;
typedef struct HybridEntityBlockFormEvent HybridEntityBlockFormEvent;
typedef struct HybridSculkBloomEvent HybridSculkBloomEvent;
typedef struct HybridBlockItemEvent HybridBlockItemEvent;
typedef struct HybridPlayerBlockChangeEvent HybridPlayerBlockChangeEvent;
typedef struct HybridBeaconApplyEvent HybridBeaconApplyEvent;
typedef struct HybridBlockBreakBlockEvent HybridBlockBreakBlockEvent;
typedef struct HybridBreakProgressEvent HybridBreakProgressEvent;
typedef struct HybridPreDispenseEvent HybridPreDispenseEvent;
typedef struct HybridShearBlockEvent HybridShearBlockEvent;
typedef struct HybridTargetHitEvent HybridTargetHitEvent;
typedef struct HybridBlockDestroyEvent HybridBlockDestroyEvent;
typedef struct HybridCompostEvent HybridCompostEvent;
typedef struct HybridBlockGameEvent HybridBlockGameEvent;
typedef struct HybridMenuEvent HybridMenuEvent;
typedef struct HybridClickEvent HybridClickEvent;
typedef struct HybridDragEvent HybridDragEvent;
typedef struct HybridCraftPrepareEvent HybridCraftPrepareEvent;
typedef struct HybridCraftEvent HybridCraftEvent;
typedef struct HybridAnvilPrepareEvent HybridAnvilPrepareEvent;
typedef struct HybridSmeltEvent HybridSmeltEvent;
typedef struct HybridFuelBurnEvent HybridFuelBurnEvent;
typedef struct HybridFurnaceExtractEvent HybridFurnaceExtractEvent;
typedef struct HybridItemMoveEvent HybridItemMoveEvent;
typedef struct HybridEnchantEvent HybridEnchantEvent;
typedef struct HybridBrewEvent HybridBrewEvent;
typedef struct HybridResultPrepareEvent HybridResultPrepareEvent;
typedef struct HybridEnchantOffer HybridEnchantOffer;
typedef struct HybridEnchantPrepareEvent HybridEnchantPrepareEvent;
typedef struct HybridCookStartEvent HybridCookStartEvent;
typedef struct HybridBrewFuelEvent HybridBrewFuelEvent;
typedef struct HybridContainerPickupEvent HybridContainerPickupEvent;
typedef struct HybridHopperSearchEvent HybridHopperSearchEvent;
typedef struct HybridCrafterCraftEvent HybridCrafterCraftEvent;
typedef struct HybridCreativeSlotEvent HybridCreativeSlotEvent;
typedef struct HybridTradeSelectEvent HybridTradeSelectEvent;
typedef struct HybridPlayerTradeEvent HybridPlayerTradeEvent;
typedef struct HybridTradeEvent HybridTradeEvent;
typedef struct HybridSlotChangeEvent HybridSlotChangeEvent;
typedef struct HybridRecipeDiscoverEvent HybridRecipeDiscoverEvent;
typedef struct HybridMenuSelectEvent HybridMenuSelectEvent;
typedef struct HybridBeaconEffectEvent HybridBeaconEffectEvent;
typedef struct HybridBundleSelectEvent HybridBundleSelectEvent;
typedef struct HybridAnvilDamageEvent HybridAnvilDamageEvent;
typedef struct HybridLecternEvent HybridLecternEvent;
typedef struct HybridVehicleDamageEvent HybridVehicleDamageEvent;
typedef struct HybridVehicleMoveEvent HybridVehicleMoveEvent;
typedef struct HybridVehicleBlockEvent HybridVehicleBlockEvent;
typedef struct HybridVehicleCollisionEvent HybridVehicleCollisionEvent;
typedef struct HybridChunkEvent HybridChunkEvent;
typedef struct HybridStructureGenerateEvent HybridStructureGenerateEvent;
typedef struct HybridStructuresLocateEvent HybridStructuresLocateEvent;
typedef struct HybridChunksSavedEvent HybridChunksSavedEvent;
typedef struct HybridWorldEvent HybridWorldEvent;
typedef struct HybridWeatherChangeEvent HybridWeatherChangeEvent;
typedef struct HybridTimeSkipEvent HybridTimeSkipEvent;
typedef struct HybridPortalCreateEvent HybridPortalCreateEvent;
typedef struct HybridWorldLoadEvent HybridWorldLoadEvent;
typedef struct HybridOverloadEvent HybridOverloadEvent;
typedef struct HybridSpawnChangeEvent HybridSpawnChangeEvent;
typedef struct HybridDifficultyEvent HybridDifficultyEvent;
typedef struct HybridGameRuleEvent HybridGameRuleEvent;
typedef struct HybridBorderEvent HybridBorderEvent;
typedef struct HybridLightningEvent HybridLightningEvent;
typedef struct HybridRaidEvent HybridRaidEvent;
typedef struct HybridFormResponseEvent HybridFormResponseEvent;
typedef struct HybridChunkEntitiesEvent HybridChunkEntitiesEvent;
typedef struct HybridVoiceEvent HybridVoiceEvent;
typedef struct HybridClientOptionsEvent HybridClientOptionsEvent;
typedef struct HybridClientLoadedEvent HybridClientLoadedEvent;
typedef struct HybridInputEvent HybridInputEvent;
typedef struct HybridArmSwingEvent HybridArmSwingEvent;
typedef struct HybridUnknownEntityEvent HybridUnknownEntityEvent;
typedef struct HybridRecipeBookSettingsEvent HybridRecipeBookSettingsEvent;
typedef struct HybridConnectionCloseEvent HybridConnectionCloseEvent;
typedef struct HybridSpawnLocationEvent HybridSpawnLocationEvent;
typedef struct HybridServerCommandEvent HybridServerCommandEvent;
typedef struct HybridUnknownCommandEvent HybridUnknownCommandEvent;
typedef struct HybridMaintenanceEvent HybridMaintenanceEvent;
typedef struct HybridRestartEvent HybridRestartEvent;
typedef struct HybridBackupEvent HybridBackupEvent;
typedef struct HybridPregenEvent HybridPregenEvent;
typedef struct HybridServerListPingEvent HybridServerListPingEvent;
typedef struct HybridTickEvent HybridTickEvent;
typedef struct HybridPluginStateEvent HybridPluginStateEvent;
typedef struct HybridReloadEvent HybridReloadEvent;
typedef struct HybridCommandRegisteredEvent HybridCommandRegisteredEvent;
typedef struct HybridCommandNode HybridCommandNode;
typedef struct HybridCommandSpec HybridCommandSpec;
typedef struct HybridSender HybridSender;
typedef struct HybridCommandArg HybridCommandArg;
typedef struct HybridCommandInvocation HybridCommandInvocation;
typedef struct HybridCommandResult HybridCommandResult;
typedef struct HybridServerCommand HybridServerCommand;
typedef struct HybridSuggestRequest HybridSuggestRequest;
typedef struct HybridChatSpec HybridChatSpec;
typedef struct HybridTitleSpec HybridTitleSpec;
typedef struct HybridSoundSpec HybridSoundSpec;
typedef struct HybridParticleSpec HybridParticleSpec;
typedef struct HybridPlayerInfo HybridPlayerInfo;
typedef struct HybridClientInfo HybridClientInfo;
typedef struct HybridPlayerState HybridPlayerState;
typedef struct HybridBlockChange HybridBlockChange;
typedef struct HybridSignSpec HybridSignSpec;
typedef struct HybridEquipmentItem HybridEquipmentItem;
typedef struct HybridResourcePackSpec HybridResourcePackSpec;
typedef struct HybridPlayTimes HybridPlayTimes;
typedef struct HybridPlayerPosition HybridPlayerPosition;
typedef struct HybridKnownPlayer HybridKnownPlayer;
typedef struct HybridPlayerSnapshot HybridPlayerSnapshot;
typedef struct HybridTeamInfo HybridTeamInfo;
typedef struct HybridObjectiveInfo HybridObjectiveInfo;
typedef struct HybridScoreInfo HybridScoreInfo;
typedef struct HybridBossBarState HybridBossBarState;
typedef struct HybridBossBarInfo HybridBossBarInfo;
typedef struct HybridEntityBarState HybridEntityBarState;
typedef struct HybridEntityBarInfo HybridEntityBarInfo;
typedef struct HybridServerStats HybridServerStats;
typedef struct HybridAccessEntry HybridAccessEntry;
typedef struct HybridDamageSpec HybridDamageSpec;
typedef struct HybridSpawnSpec HybridSpawnSpec;
typedef struct HybridEntityInfo HybridEntityInfo;
typedef struct HybridAttributeValue HybridAttributeValue;
typedef struct HybridAttributeModifier HybridAttributeModifier;
typedef struct HybridEffectSpec HybridEffectSpec;
typedef struct HybridActionSpec HybridActionSpec;
typedef struct HybridGoalMob HybridGoalMob;
typedef struct HybridGoalAction HybridGoalAction;
typedef struct HybridGoalSpec HybridGoalSpec;
typedef struct HybridNpcSpec HybridNpcSpec;
typedef struct HybridContextGoalSpec HybridContextGoalSpec;
typedef struct HybridGoalInfo HybridGoalInfo;
typedef struct HybridPathPoint HybridPathPoint;
typedef struct HybridWorldCreate HybridWorldCreate;
typedef struct HybridWorldInfo HybridWorldInfo;
typedef struct HybridWeatherInfo HybridWeatherInfo;
typedef struct HybridBorderInfo HybridBorderInfo;
typedef struct HybridExplosionSpec HybridExplosionSpec;
typedef struct HybridRaySpec HybridRaySpec;
typedef struct HybridRayHit HybridRayHit;
typedef struct HybridFeatureSpec HybridFeatureSpec;
typedef struct HybridFeatureBlock HybridFeatureBlock;
typedef struct HybridStructureHit HybridStructureHit;
typedef struct HybridDragonFightInfo HybridDragonFightInfo;
typedef struct HybridMoveQuery HybridMoveQuery;
typedef struct HybridMoveResult HybridMoveResult;
typedef struct HybridBiomeSearch HybridBiomeSearch;
typedef struct HybridBiomeHit HybridBiomeHit;
typedef struct HybridPoiHit HybridPoiHit;
typedef struct HybridClockInfo HybridClockInfo;
typedef struct HybridBroadcast HybridBroadcast;
typedef struct HybridLight HybridLight;
typedef struct HybridBlockActionSpec HybridBlockActionSpec;
typedef struct HybridBlockUpdate HybridBlockUpdate;
typedef struct HybridReadKey HybridReadKey;
typedef struct HybridBellState HybridBellState;
typedef struct HybridChunkSection HybridChunkSection;
typedef struct HybridChunkData HybridChunkData;
typedef struct HybridChunkRequestSpec HybridChunkRequestSpec;
typedef struct HybridStructureRef HybridStructureRef;
typedef struct HybridHolder HybridHolder;
typedef struct HybridMerchantOffer HybridMerchantOffer;
typedef struct HybridSlotItem HybridSlotItem;
typedef struct HybridMenuSpec HybridMenuSpec;
typedef struct HybridMerchantMenuInfo HybridMerchantMenuInfo;
typedef struct HybridAnvilState HybridAnvilState;
typedef struct HybridMenuTarget HybridMenuTarget;
typedef struct HybridRecipeChoice HybridRecipeChoice;
typedef struct HybridRecipeIngredient HybridRecipeIngredient;
typedef struct HybridPatternKey HybridPatternKey;
typedef struct HybridRecipe HybridRecipe;
typedef struct HybridToastSpec HybridToastSpec;
typedef struct HybridAdvancementDisplay HybridAdvancementDisplay;
typedef struct HybridAdvancementRequirement HybridAdvancementRequirement;
typedef struct HybridAdvancementInfo HybridAdvancementInfo;
typedef struct HybridCriterionProgress HybridCriterionProgress;
typedef struct HybridTaskSpec HybridTaskSpec;
typedef struct HybridPacketSpec HybridPacketSpec;
typedef struct HybridPacketOut HybridPacketOut;
typedef struct HybridPacketEvent HybridPacketEvent;
typedef struct HybridTransactionSpec HybridTransactionSpec;
typedef struct HybridTransactionEvent HybridTransactionEvent;
typedef struct HybridGenWorld HybridGenWorld;
typedef struct HybridGenStepMask HybridGenStepMask;
typedef struct HybridGenChunk HybridGenChunk;
typedef struct HybridGenBlockEntity HybridGenBlockEntity;
typedef struct HybridGeneratorSpec HybridGeneratorSpec;
typedef struct HybridPopulatorSpec HybridPopulatorSpec;
typedef struct HybridPlayerDataWorld HybridPlayerDataWorld;
typedef struct HybridPlayerDataSpec HybridPlayerDataSpec;
typedef struct HybridHostedPlugin HybridHostedPlugin;
typedef struct HybridChildPlugin HybridChildPlugin;
typedef struct HybridHangReport HybridHangReport;
typedef struct HybridBedrockPlayer HybridBedrockPlayer;
typedef struct HybridLootParams HybridLootParams;
typedef struct HybridRaidInfo HybridRaidInfo;
typedef struct HybridMapInfo HybridMapInfo;
typedef struct HybridStructureTransformer HybridStructureTransformer;
typedef struct HybridBarSpec HybridBarSpec;
typedef struct HybridObjectiveSpec HybridObjectiveSpec;
typedef struct HybridScoreSpec HybridScoreSpec;
typedef struct HybridTeamSpec HybridTeamSpec;
typedef struct HybridClientBorder HybridClientBorder;
typedef struct HybridAnimationSpec HybridAnimationSpec;
typedef struct HybridLevelEventSpec HybridLevelEventSpec;
typedef struct HybridLookSpec HybridLookSpec;
typedef struct HybridShownEffect HybridShownEffect;
typedef struct HybridFakeEntitySpec HybridFakeEntitySpec;
typedef struct HybridTabEntry HybridTabEntry;
typedef struct HybridMapCursor HybridMapCursor;
typedef struct HybridMapUpdate HybridMapUpdate;
typedef struct HybridServerLink HybridServerLink;
typedef struct HybridPlaceSpec HybridPlaceSpec;
typedef struct HybridTemplateInfo HybridTemplateInfo;
typedef struct HybridTrimWorld HybridTrimWorld;
typedef struct HybridTrimRegion HybridTrimRegion;
typedef struct HybridTrimChunk HybridTrimChunk;
typedef struct HybridTrimArea HybridTrimArea;
typedef struct HybridTrimRemoved HybridTrimRemoved;
typedef struct HybridTrimRestored HybridTrimRestored;
typedef struct HybridTrimRun HybridTrimRun;
typedef struct HybridLifecycle HybridLifecycle;
typedef struct HybridData HybridData;
typedef struct HybridEvents HybridEvents;
typedef struct HybridCommands HybridCommands;
typedef struct HybridPlayers HybridPlayers;
typedef struct HybridScoreboard HybridScoreboard;
typedef struct HybridBossBars HybridBossBars;
typedef struct HybridServer HybridServer;
typedef struct HybridEntities HybridEntities;
typedef struct HybridAi HybridAi;
typedef struct HybridWorlds HybridWorlds;
typedef struct HybridBlocks HybridBlocks;
typedef struct HybridChunks HybridChunks;
typedef struct HybridItems HybridItems;
typedef struct HybridInventories HybridInventories;
typedef struct HybridMenuTargets HybridMenuTargets;
typedef struct HybridMenuStorage HybridMenuStorage;
typedef struct HybridRecipes HybridRecipes;
typedef struct HybridAdvancements HybridAdvancements;
typedef struct HybridScheduler HybridScheduler;
typedef struct HybridNetwork HybridNetwork;
typedef struct HybridSlots HybridSlots;
typedef struct HybridHosting HybridHosting;
typedef struct HybridBedrock HybridBedrock;
typedef struct HybridLoot HybridLoot;
typedef struct HybridRaids HybridRaids;
typedef struct HybridMaps HybridMaps;
typedef struct HybridWorldgen HybridWorldgen;
typedef struct HybridClient HybridClient;
typedef struct HybridStructures HybridStructures;
typedef struct HybridTrim HybridTrim;

/**
 * Result of a call: `status::OK` or an error code of `status`.
 */
typedef int32_t HybridStatus;

/**
 * Identifies the calling plugin in host calls; the host passes it to `load`.
 */
typedef uint32_t HybridPluginId;

/**
 * A boolean: 0 or 1.
 */
typedef uint32_t HybridBool;

/**
 * A run-scoped number for a name of a registry entry (block, item, entity type, effect,
 * attribute, damage type, biome, ...): the same name gives the same key in every
 * plugin until the server stops. 0 is no key (`key::NONE`).
 */
typedef uint32_t HybridKey;

/**
 * A run-scoped numeric block state id (`block_state::NONE` for none).
 */
typedef uint32_t HybridBlockState;

/**
 * An item stack owned by the host (`item_stack::EMPTY` is the empty stack). Handles
 * a plugin creates or gets as results are its own until it releases them
 * (`items.release`); handles in event records are borrowed for the call.
 */
typedef uint64_t HybridItemStack;

/** An array the caller passes. */
typedef struct HybridItems_AdvancementRequirement { const HybridAdvancementRequirement *ptr; size_t len; } HybridItems_AdvancementRequirement;

/** An array the caller passes. */
typedef struct HybridItems_BlockChange { const HybridBlockChange *ptr; size_t len; } HybridItems_BlockChange;

/** An array the caller passes. */
typedef struct HybridItems_BlockPos { const HybridBlockPos *ptr; size_t len; } HybridItems_BlockPos;

/** An array the caller passes. */
typedef struct HybridItems_BlockState { const HybridBlockState *ptr; size_t len; } HybridItems_BlockState;

/** An array the caller passes. */
typedef struct HybridItems_CommandArg { const HybridCommandArg *ptr; size_t len; } HybridItems_CommandArg;

/** An array the caller passes. */
typedef struct HybridItems_CommandNode { const HybridCommandNode *ptr; size_t len; } HybridItems_CommandNode;

/** An array the caller passes. */
typedef struct HybridItems_EquipmentChange { const HybridEquipmentChange *ptr; size_t len; } HybridItems_EquipmentChange;

/** An array the caller passes. */
typedef struct HybridItems_EquipmentItem { const HybridEquipmentItem *ptr; size_t len; } HybridItems_EquipmentItem;

/** An array the caller passes. */
typedef struct HybridItems_GenBlockEntity { const HybridGenBlockEntity *ptr; size_t len; } HybridItems_GenBlockEntity;

/** An array the caller passes. */
typedef struct HybridItems_GenChunk { const HybridGenChunk *ptr; size_t len; } HybridItems_GenChunk;

/** An array the caller passes. */
typedef struct HybridItems_HostedPlugin { const HybridHostedPlugin *ptr; size_t len; } HybridItems_HostedPlugin;

/** An array the caller passes. */
typedef struct HybridItems_ItemStack { const HybridItemStack *ptr; size_t len; } HybridItems_ItemStack;

/** An array the caller passes. */
typedef struct HybridItems_Key { const HybridKey *ptr; size_t len; } HybridItems_Key;

/** An array the caller passes. */
typedef struct HybridItems_MapCursor { const HybridMapCursor *ptr; size_t len; } HybridItems_MapCursor;

/** An array the caller passes. */
typedef struct HybridItems_MerchantOffer { const HybridMerchantOffer *ptr; size_t len; } HybridItems_MerchantOffer;

/** An array the caller passes. */
typedef struct HybridItems_PatternKey { const HybridPatternKey *ptr; size_t len; } HybridItems_PatternKey;

/** An array the caller passes. */
typedef struct HybridItems_PlayerMove { const HybridPlayerMove *ptr; size_t len; } HybridItems_PlayerMove;

/** An array the caller passes. */
typedef struct HybridItems_RecipeChoice { const HybridRecipeChoice *ptr; size_t len; } HybridItems_RecipeChoice;

/** An array the caller passes. */
typedef struct HybridItems_RecipeIngredient { const HybridRecipeIngredient *ptr; size_t len; } HybridItems_RecipeIngredient;

/** An array the caller passes. */
typedef struct HybridItems_ServerLink { const HybridServerLink *ptr; size_t len; } HybridItems_ServerLink;

/** An array the caller passes. */
typedef struct HybridItems_SlotItem { const HybridSlotItem *ptr; size_t len; } HybridItems_SlotItem;

/** An array the caller passes. */
typedef struct HybridItems_Str { const HybridStr *ptr; size_t len; } HybridItems_Str;

/** An array the caller passes. */
typedef struct HybridItems_SuggestionEntry { const HybridSuggestionEntry *ptr; size_t len; } HybridItems_SuggestionEntry;

/** An array the caller passes. */
typedef struct HybridItems_Text { const HybridText *ptr; size_t len; } HybridItems_Text;

/** An array the caller passes. */
typedef struct HybridItems_Uuid { const HybridUuid *ptr; size_t len; } HybridItems_Uuid;

/** An array the caller passes. */
typedef struct HybridItems_i32 { const int32_t *ptr; size_t len; } HybridItems_i32;

/** An array the caller passes. */
typedef struct HybridItems_i64 { const int64_t *ptr; size_t len; } HybridItems_i64;

/** An array the caller passes. */
typedef struct HybridItems_u32 { const uint32_t *ptr; size_t len; } HybridItems_u32;

/** An array the caller passes. */
typedef struct HybridItems_u64 { const uint64_t *ptr; size_t len; } HybridItems_u64;

/** An array the caller passes. */
typedef struct HybridItems_u8 { const uint8_t *ptr; size_t len; } HybridItems_u8;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_BlockState { HybridBlockState *ptr; size_t len; } HybridItemsMut_BlockState;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_Bool { HybridBool *ptr; size_t len; } HybridItemsMut_Bool;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_ChunkSection { HybridChunkSection *ptr; size_t len; } HybridItemsMut_ChunkSection;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_EnchantOffer { HybridEnchantOffer *ptr; size_t len; } HybridItemsMut_EnchantOffer;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_ItemStack { HybridItemStack *ptr; size_t len; } HybridItemsMut_ItemStack;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_PhysicsEntry { HybridPhysicsEntry *ptr; size_t len; } HybridItemsMut_PhysicsEntry;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_Value { HybridValue *ptr; size_t len; } HybridItemsMut_Value;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_f64 { double *ptr; size_t len; } HybridItemsMut_f64;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_i32 { int32_t *ptr; size_t len; } HybridItemsMut_i32;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_u16 { uint16_t *ptr; size_t len; } HybridItemsMut_u16;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_u32 { uint32_t *ptr; size_t len; } HybridItemsMut_u32;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_u64 { uint64_t *ptr; size_t len; } HybridItemsMut_u64;

/** A caller-owned array the callee fills. */
typedef struct HybridItemsMut_u8 { uint8_t *ptr; size_t len; } HybridItemsMut_u8;

/** Receives a list one element after another. */
typedef struct HybridListSink_Aabb { uint32_t size; void *state; void (*push)(void *state, const HybridAabb *item); } HybridListSink_Aabb;

/** Receives a list one element after another. */
typedef struct HybridListSink_AdvancementInfo { uint32_t size; void *state; void (*push)(void *state, const HybridAdvancementInfo *item); } HybridListSink_AdvancementInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_AttributeModifier { uint32_t size; void *state; void (*push)(void *state, const HybridAttributeModifier *item); } HybridListSink_AttributeModifier;

/** Receives a list one element after another. */
typedef struct HybridListSink_BedrockPlayer { uint32_t size; void *state; void (*push)(void *state, const HybridBedrockPlayer *item); } HybridListSink_BedrockPlayer;

/** Receives a list one element after another. */
typedef struct HybridListSink_BossBarInfo { uint32_t size; void *state; void (*push)(void *state, const HybridBossBarInfo *item); } HybridListSink_BossBarInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_ClientInfo { uint32_t size; void *state; void (*push)(void *state, const HybridClientInfo *item); } HybridListSink_ClientInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_CriterionProgress { uint32_t size; void *state; void (*push)(void *state, const HybridCriterionProgress *item); } HybridListSink_CriterionProgress;

/** Receives a list one element after another. */
typedef struct HybridListSink_DataValue { uint32_t size; void *state; void (*push)(void *state, const HybridDataValue *item); } HybridListSink_DataValue;

/** Receives a list one element after another. */
typedef struct HybridListSink_EntityBarInfo { uint32_t size; void *state; void (*push)(void *state, const HybridEntityBarInfo *item); } HybridListSink_EntityBarInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_EntityInfo { uint32_t size; void *state; void (*push)(void *state, const HybridEntityInfo *item); } HybridListSink_EntityInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_FeatureBlock { uint32_t size; void *state; void (*push)(void *state, const HybridFeatureBlock *item); } HybridListSink_FeatureBlock;

/** Receives a list one element after another. */
typedef struct HybridListSink_GameInfo { uint32_t size; void *state; void (*push)(void *state, const HybridGameInfo *item); } HybridListSink_GameInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_GoalInfo { uint32_t size; void *state; void (*push)(void *state, const HybridGoalInfo *item); } HybridListSink_GoalInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_ItemStack { uint32_t size; void *state; void (*push)(void *state, const HybridItemStack *item); } HybridListSink_ItemStack;

/** Receives a list one element after another. */
typedef struct HybridListSink_KnownPlayer { uint32_t size; void *state; void (*push)(void *state, const HybridKnownPlayer *item); } HybridListSink_KnownPlayer;

/** Receives a list one element after another. */
typedef struct HybridListSink_MerchantOffer { uint32_t size; void *state; void (*push)(void *state, const HybridMerchantOffer *item); } HybridListSink_MerchantOffer;

/** Receives a list one element after another. */
typedef struct HybridListSink_ObjectiveInfo { uint32_t size; void *state; void (*push)(void *state, const HybridObjectiveInfo *item); } HybridListSink_ObjectiveInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_PathPoint { uint32_t size; void *state; void (*push)(void *state, const HybridPathPoint *item); } HybridListSink_PathPoint;

/** Receives a list one element after another. */
typedef struct HybridListSink_PlayerPosition { uint32_t size; void *state; void (*push)(void *state, const HybridPlayerPosition *item); } HybridListSink_PlayerPosition;

/** Receives a list one element after another. */
typedef struct HybridListSink_PlayerSnapshot { uint32_t size; void *state; void (*push)(void *state, const HybridPlayerSnapshot *item); } HybridListSink_PlayerSnapshot;

/** Receives a list one element after another. */
typedef struct HybridListSink_PluginEntry { uint32_t size; void *state; void (*push)(void *state, const HybridPluginEntry *item); } HybridListSink_PluginEntry;

/** Receives a list one element after another. */
typedef struct HybridListSink_PoiHit { uint32_t size; void *state; void (*push)(void *state, const HybridPoiHit *item); } HybridListSink_PoiHit;

/** Receives a list one element after another. */
typedef struct HybridListSink_RaidInfo { uint32_t size; void *state; void (*push)(void *state, const HybridRaidInfo *item); } HybridListSink_RaidInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_Recipe { uint32_t size; void *state; void (*push)(void *state, const HybridRecipe *item); } HybridListSink_Recipe;

/** Receives a list one element after another. */
typedef struct HybridListSink_ScoreInfo { uint32_t size; void *state; void (*push)(void *state, const HybridScoreInfo *item); } HybridListSink_ScoreInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_ServerCommand { uint32_t size; void *state; void (*push)(void *state, const HybridServerCommand *item); } HybridListSink_ServerCommand;

/** Receives a list one element after another. */
typedef struct HybridListSink_Str { uint32_t size; void *state; void (*push)(void *state, const HybridStr *item); } HybridListSink_Str;

/** Receives a list one element after another. */
typedef struct HybridListSink_StructureRef { uint32_t size; void *state; void (*push)(void *state, const HybridStructureRef *item); } HybridListSink_StructureRef;

/** Receives a list one element after another. */
typedef struct HybridListSink_TeamInfo { uint32_t size; void *state; void (*push)(void *state, const HybridTeamInfo *item); } HybridListSink_TeamInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_TrimArea { uint32_t size; void *state; void (*push)(void *state, const HybridTrimArea *item); } HybridListSink_TrimArea;

/** Receives a list one element after another. */
typedef struct HybridListSink_TrimChunk { uint32_t size; void *state; void (*push)(void *state, const HybridTrimChunk *item); } HybridListSink_TrimChunk;

/** Receives a list one element after another. */
typedef struct HybridListSink_TrimRegion { uint32_t size; void *state; void (*push)(void *state, const HybridTrimRegion *item); } HybridListSink_TrimRegion;

/** Receives a list one element after another. */
typedef struct HybridListSink_Uuid { uint32_t size; void *state; void (*push)(void *state, const HybridUuid *item); } HybridListSink_Uuid;

/** Receives a list one element after another. */
typedef struct HybridListSink_WorldHandle { uint32_t size; void *state; void (*push)(void *state, const HybridWorldHandle *item); } HybridListSink_WorldHandle;

/** Receives a list one element after another. */
typedef struct HybridListSink_WorldInfo { uint32_t size; void *state; void (*push)(void *state, const HybridWorldInfo *item); } HybridListSink_WorldInfo;

/** Receives a list one element after another. */
typedef struct HybridListSink_i64 { uint32_t size; void *state; void (*push)(void *state, const int64_t *item); } HybridListSink_i64;

/** Receives a list one element after another. */
typedef struct HybridListSink_u32 { uint32_t size; void *state; void (*push)(void *state, const uint32_t *item); } HybridListSink_u32;

/**
 * Receives bytes (copied by the receiver before it returns).
 */
typedef void (*HybridByteSinkFn)(void *state, HybridBytes data);

/**
 * The plugin's entry point, exported as `hybrid_plugin_abi`.
 */
typedef const HybridPluginInfo * (*HybridEntryFn)(void);

/**
 * `PluginInfo::load`: fetch interfaces, register commands, events and providers.
 */
typedef HybridStatus (*HybridLoadFn)(const HybridHostRoot *root, HybridPluginId plugin);

/**
 * `PluginInfo::enable` and `PluginInfo::disable`.
 */
typedef HybridStatus (*HybridLifecycleFn)(HybridContext *ctx);

/**
 * `PluginInfo::save_state`: writes the state to keep over a development reload.
 */
typedef HybridStatus (*HybridSaveStateFn)(const HybridByteSink *sink);

/**
 * `PluginInfo::restore_state`: takes over the state written by the previous build.
 */
typedef HybridStatus (*HybridRestoreStateFn)(HybridBytes state);

/**
 * Frees user data once the host no longer needs it, exactly once. A call that hands
 * user data over and fails never calls it: the caller keeps its data.
 */
typedef void (*HybridDropFn)(void *user);

/**
 * Replaces a text (copied by the receiver before it returns; `format` from
 * `text_format`).
 */
typedef void (*HybridTextSetFn)(void *state, HybridStr text, uint32_t format);

/**
 * Replaces a list of item stacks (the host copies the stacks before it returns).
 */
typedef void (*HybridItemsSetFn)(void *state, HybridItems_ItemStack items);

/**
 * Since 1.7. Changes an entry of a data-driven registry while the server loads its data
 * packs (`modify_registry`): `json` is the entry as merged from every pack; a handler
 * writes its replacement to `out` (an empty text: unchanged). An error status keeps
 * the entry.
 */
typedef HybridStatus (*HybridRegistryEntryFn)(void *user, HybridStr registry, HybridStr entry, HybridStr json, const HybridTextOut *out);

/**
 * An event handler; `event` points to the record of the event's kind.
 */
typedef HybridStatus (*HybridEventFn)(void *user, HybridContext *ctx, HybridEventHeader *event);

/**
 * Runs a command; `result` receives the command's result value.
 */
typedef HybridStatus (*HybridCommandFn)(void *user, HybridContext *ctx, const HybridCommandInvocation *invocation, int32_t *result);

/**
 * Answers a custom suggestion provider of a command argument.
 */
typedef HybridStatus (*HybridSuggestFn)(void *user, HybridContext *ctx, const HybridSuggestRequest *request, const HybridListSink_Str *sink);

/**
 * Asks a plugin goal whether it should run (non-zero: yes).
 */
typedef HybridBool (*HybridGoalCheckFn)(void *user, const HybridGoalMob *mob);

/**
 * Starts or stops a plugin goal.
 */
typedef void (*HybridGoalFn)(void *user, const HybridGoalMob *mob);

/**
 * Ticks a plugin goal: it writes what the mob does to `action`.
 */
typedef void (*HybridGoalTickFn)(void *user, const HybridGoalMob *mob, HybridGoalAction *action);

/**
 * Since 1.1. `GoalCheckFn` of a goal with a context (`ContextGoalSpec`).
 */
typedef HybridBool (*HybridContextGoalCheckFn)(void *user, HybridContext *ctx, const HybridGoalMob *mob);

/**
 * Since 1.1. `GoalFn` of a goal with a context.
 */
typedef void (*HybridContextGoalFn)(void *user, HybridContext *ctx, const HybridGoalMob *mob);

/**
 * Since 1.1. `GoalTickFn` of a goal with a context.
 */
typedef void (*HybridContextGoalTickFn)(void *user, HybridContext *ctx, const HybridGoalMob *mob, HybridGoalAction *action);

/**
 * A scheduled task.
 */
typedef HybridStatus (*HybridTaskFn)(void *user, HybridContext *ctx);

/**
 * A packet listener; the event is valid for the call.
 */
typedef HybridStatus (*HybridPacketFn)(void *user, HybridContext *ctx, HybridPacketEvent *event);

/**
 * Replaces a packet's body (copied by the host before it returns);
 * `status::INVALID_ARGUMENT` for an empty or oversized body.
 */
typedef HybridStatus (*HybridPacketSetFn)(void *state, HybridBytes body);

/**
 * Puts a packet body before or after the packet a listener sees (`packet_place`).
 */
typedef HybridStatus (*HybridPacketInsertFn)(void *state, uint32_t place, HybridBytes body);

/**
 * Puts a transaction before or after the packet a listener sees (`packet_place`) and
 * writes its id.
 */
typedef HybridStatus (*HybridPacketTransactionFn)(void *state, uint32_t place, int32_t *id);

/**
 * A transaction handler: a client answered a transaction of the plugin.
 */
typedef HybridStatus (*HybridTransactionFn)(void *user, HybridContext *ctx, const HybridTransactionEvent *event);

/**
 * Creates the generator of one world; a null instance keeps the built-in generator (a
 * named generator: the world does not start).
 */
typedef HybridStatus (*HybridGeneratorCreateFn)(void *user, const HybridGenWorld *world, void **instance);

/**
 * Destroys a generator instance.
 */
typedef void (*HybridGeneratorDestroyFn)(void *instance);

/**
 * Writes the steps of a generator instance to `out`.
 */
typedef HybridStatus (*HybridGeneratorStepsFn)(void *instance, HybridGenStepMask *out);

/**
 * Runs the plugin's part of one generation step (`step`, one of `gen_step`) on a
 * batch of chunks.
 */
typedef HybridStatus (*HybridGeneratorStepFn)(void *instance, uint32_t step, HybridItems_GenChunk chunks);

/**
 * Since 1.3. Replaces the POPULATE call to `run_step`. Each synchronous sink write
 * on the calling thread adds one entity as UTF-8 SNBT with id and absolute Pos
 * inside a supplied area. The sink is valid only during the call.
 */
typedef HybridStatus (*HybridGeneratorPopulateFn)(void *instance, HybridItems_GenChunk chunks, const HybridByteSink *entities);

/**
 * Since 1.5. Like `GeneratorPopulateFn`, with the existing block entities of the
 * supplied areas. The records and their contents are read-only for the duration
 * of the callback. Reading a record requires no write to the sink.
 */
typedef HybridStatus (*HybridGeneratorPopulateDataFn)(void *instance, HybridItems_GenChunk chunks, HybridItems_GenBlockEntity blocks, const HybridByteSink *entities);

/**
 * Writes the biomes the plugin's biome step gives at `positions` to `out` (one
 * `GenWorld::biomes` id per position; `out` is pre-filled with the world's default
 * biome). Positions are the lowest corners of 4×4×4 cells, which the built-in
 * structures check (starts, stronghold rings) as Bukkit's custom biome source answers
 * them. Called from many threads at once.
 */
typedef HybridStatus (*HybridGeneratorBiomesFn)(void *instance, HybridItems_BlockPos positions, HybridItemsMut_u32 out);

/**
 * Populates a batch of generated chunks: their blocks are filled in, changes are kept.
 */
typedef HybridStatus (*HybridPopulateFn)(void *user, const HybridGenWorld *world, HybridItems_GenChunk chunks);

/**
 * A permission provider: writes one of `commands::permission` to `out`.
 */
typedef HybridStatus (*HybridPermissionFn)(void *user, HybridUuid player, HybridStr node, uint32_t *out);

/**
 * Since 1.6. Like `PermissionFn`, with the checked player's original location
 * for a command, or null outside a player command source. Valid only during the call.
 */
typedef HybridStatus (*HybridPermissionWithLocationFn)(void *user, HybridUuid player, HybridStr node, const HybridLocation *location, uint32_t *out);

/**
 * Since 1.2. Opens the player data store for the server's world, once at startup
 * before any other call (again after `close` when the server starts anew in the same
 * process). A failure stops the start.
 */
typedef HybridStatus (*HybridPlayerDataOpenFn)(void *user, const HybridPlayerDataWorld *world);

/**
 * Since 1.2. Writes the record `record` (`player_record`) of `player` to `out`
 * (in one or more pieces). `status::OK` with nothing written: the player has no
 * such record. Any other status is a failure, never "no record": the player's join is
 * refused and nothing is written over the record. `status::UNSUPPORTED` for a
 * record kind the store does not know. From any thread, also while a write runs.
 */
typedef HybridStatus (*HybridPlayerDataReadFn)(void *user, HybridUuid player, uint32_t record, const HybridByteSink *out);

/**
 * Since 1.2. Replaces the record `record` of `player` with `data` (valid for the
 * call). Writes come one after another in the server's order, from one thread that is
 * never a tick's.
 */
typedef HybridStatus (*HybridPlayerDataWriteFn)(void *user, HybridUuid player, uint32_t record, HybridBytes data);

/**
 * Since 1.2. Pushes every player with a `player_record::DATA` record to `out`. From
 * any thread.
 */
typedef HybridStatus (*HybridPlayerDataKnownFn)(void *user, const HybridListSink_Uuid *out);

/**
 * Since 1.2. The server stops: called once after the last write, which the store
 * answers until then (also after the plugin's `disable`, which comes first).
 */
typedef void (*HybridPlayerDataCloseFn)(void *user);

/**
 * Since 1.2. Writes a plugin's report about a hang into `sink` (see
 * `set_hang_report`).
 */
typedef void (*HybridHangReportFn)(void *user, const HybridByteSink *sink);

/**
 * A block transformer: the block `current` (the structure's, or what an earlier
 * transformer made of it) is about to be placed at `pos`, where `world` is now; writes
 * the block to place to `out` (pre-filled with `current`).
 */
typedef HybridStatus (*HybridTransformBlockFn)(void *user, HybridBlockPos pos, HybridBlockState current, HybridBlockState world, HybridBlockState *out);

/**
 * An entity transformer: the structure is about to add an entity, `data` its SNBT
 * with `id` and `Pos`; writes to `keep` (pre-filled with true) whether it is added,
 * and may replace its SNBT through `data_out` (an unreadable one keeps the old).
 */
typedef HybridStatus (*HybridTransformEntityFn)(void *user, HybridStr data, const HybridTextOut *data_out, HybridBool *keep);

/**
 * A borrowed UTF-8 string, valid for the call.
 */
struct HybridStr {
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
struct HybridBytes {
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
struct HybridStrBuf {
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
struct HybridUuid {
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
struct HybridBlockPos {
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
struct HybridVec3 {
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
struct HybridBlockBox {
    /**
     * The lowest corner.
     */
    HybridBlockPos min;
    /**
     * The highest corner.
     */
    HybridBlockPos max;
};

/**
 * An axis-aligned box in world coordinates.
 */
struct HybridAabb {
    /**
     * The lowest corner.
     */
    HybridVec3 min;
    /**
     * The highest corner.
     */
    HybridVec3 max;
};

/**
 * The start of every event record.
 */
struct HybridEventHeader {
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
struct HybridByteSink {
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
    HybridByteSinkFn write;
};

/**
 * A world: its index and the generation of that index. A handle of a world that was
 * unloaded is refused with `status::NOT_FOUND`, also when the index is used again.
 */
struct HybridWorldHandle {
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
struct HybridText {
    /**
     * The text.
     */
    HybridStr text;
    /**
     * One of `text_format`.
     */
    uint32_t format;
};

/**
 * A place in a world.
 */
struct HybridLocation {
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The position.
     */
    HybridVec3 pos;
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
struct HybridValue {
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
    HybridVec3 v;
    /**
     * UUIDs.
     */
    HybridUuid uuid;
    /**
     * Keys.
     */
    HybridKey key;
    /**
     * Texts (borrowed for the call).
     */
    HybridStr text;
};

/**
 * Where a task runs or who may touch something.
 */
struct HybridOwner {
    /**
     * One of `owner`.
     */
    uint32_t kind;
    /**
     * The world (`WORLD`, `REGION`).
     */
    HybridWorldHandle world;
    /**
     * The position (`REGION`).
     */
    HybridBlockPos pos;
    /**
     * The entity (`ENTITY`).
     */
    HybridUuid entity;
};

/**
 * A persistent data value: its type and its bytes.
 */
struct HybridDataValue {
    /**
     * One of `data_type`.
     */
    uint32_t kind;
    /**
     * The value.
     */
    HybridBytes bytes;
};

/**
 * Where a handler writes a replacement text.
 */
struct HybridTextOut {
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
    HybridTextSetFn set;
};

/**
 * Where a handler writes a replacement list of item stacks.
 */
struct HybridItemsOut {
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
    HybridItemsSetFn set;
};

/**
 * What a plugin library reports about itself before any other of its code runs.
 */
struct HybridPluginInfo {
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
    HybridStr sdk_version;
    /**
     * Target triple the library was built for, e.g. `x86_64-unknown-linux-gnu`.
     */
    HybridStr target;
    /**
     * Bits of `plugin_flag`.
     */
    uint32_t flags;
    /**
     * Fetches interfaces, registers commands, events and providers. Registries are
     * writable only here.
     */
    HybridLoadFn load;
    /**
     * Starts the plugin after the worlds exist (on the global owner).
     */
    HybridLifecycleFn enable;
    /**
     * Stops the plugin at shutdown or before a development reload.
     */
    HybridLifecycleFn disable;
    /**
     * Development reload: writes the state the next build takes over.
     */
    HybridSaveStateFn save_state;
    /**
     * Development reload: takes over the state of the previous build.
     */
    HybridRestoreStateFn restore_state;
};

/**
 * The root table every plugin's `load` receives.
 */
struct HybridHostRoot {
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
    const void * (*interface)(HybridPluginId plugin, HybridStr name, uint16_t major, uint16_t min_minor, uint16_t *minor_out);
    /**
     * Logs a message under the plugin's name (`level` from `log_level`); as it is
     * with `plugin_flag::NAMED_LOG`.
     */
    void (*log)(HybridPluginId plugin, uint32_t level, HybridStr message);
    /**
     * The message of this thread's last failed host call, e.g. `unknown block state
     * minecraft:stne`; `status::NOT_FOUND` when the last call succeeded.
     */
    HybridStatus (*last_error)(HybridStrBuf *out);
};

/**
 * An enabled plugin (`plugins`).
 */
struct HybridPluginEntry {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id.
     */
    HybridStr id;
    /**
     * Its version.
     */
    HybridStr version;
};

/**
 * A service another plugin offers (`find_service`).
 */
struct HybridServiceInfo {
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
struct HybridRegistryModifierSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The data-driven registry (`minecraft:enchantment`).
     */
    HybridStr registry;
    /**
     * The one entry it changes (`minecraft:sharpness`); empty for every entry.
     */
    HybridStr entry;
    /**
     * Called once per entry.
     */
    HybridRegistryEntryFn run;
    /**
     * Frees `user` when the plugin is unloaded.
     */
    HybridDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * Static facts of an entity type (`entity_type`). Since 1.3.
 */
struct HybridEntityTypeInfo {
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
struct HybridAttributeInfo {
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
struct HybridBlockTypeInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its default block state.
     */
    HybridBlockState default_state;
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
    HybridBlockState first_state;
};

/**
 * Static facts of an item type (`item_type`).
 */
struct HybridItemTypeInfo {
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
    HybridBlockState block_state;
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
struct HybridGameInfo {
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
    HybridStr minecraft;
    /**
     * The server software's name, e.g. `Hybrid`.
     */
    HybridStr brand;
    /**
     * The server software's version.
     */
    HybridStr version;
};

struct HybridBlockStateInfo {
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
    HybridKey break_sound;
    /**
     * Its step sound event.
     */
    HybridKey step_sound;
    /**
     * Its place sound event.
     */
    HybridKey place_sound;
    /**
     * Its hit sound event.
     */
    HybridKey hit_sound;
    /**
     * Its fall sound event.
     */
    HybridKey fall_sound;
};

/**
 * A handler to add (`subscribe`).
 */
struct HybridSubscribeSpec {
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
    HybridEventFn run;
    /**
     * Frees `user` once the handler is removed and no call is running.
     */
    HybridDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * An event of a kind from `kind_of`, fired by a plugin with `fire`.
 */
struct HybridCustomEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The name the kind was registered with.
     */
    HybridStr name;
    /**
     * The id of the plugin that fired it.
     */
    HybridStr source;
    /**
     * The payload, in a format the plugins agree on.
     */
    HybridBytes data;
};

/**
 * `PLAYER_JOIN` and `PLAYER_LEAVE`.
 */
struct HybridPlayerJoinEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * Its world.
     */
    HybridWorldHandle world;
    /**
     * The join or leave message as a JSON text component (empty for none).
     */
    HybridStr message;
    /**
     * Replaces the message; an empty text shows none.
     */
    const HybridTextOut *message_out;
};

/**
 * `PLAYER_LOGIN`.
 */
struct HybridLoginEvent {
    /**
     * Header; `cancelled` is non-zero while the login is refused.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * Its IP address.
     */
    HybridStr address;
    /**
     * Why the server refused it, one of `login_reason` (`ALLOWED` when not).
     */
    uint32_t reason;
    /**
     * The refusal message as a JSON text component; empty when not refused.
     */
    HybridStr message;
    /**
     * Replaces the refusal message.
     */
    const HybridTextOut *message_out;
    /**
     * Since 1.18. The address and port the client connected to, from its handshake
     * (e.g. `mc.example.org:25565`); empty when unknown.
     */
    HybridStr hostname;
};

/**
 * `PLAYER_CHAT` and `PLAYER_COMMAND`.
 */
struct HybridPlayerTextEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * The message, or the command line without `/`.
     */
    HybridStr text;
    /**
     * Replaces the text: for chat what the players see (the message stays signed, the
     * new text is sent as its unsigned content; `chat_format::CHAT_LINE` replaces the
     * whole line), for commands the command line that runs (plain).
     */
    const HybridTextOut *text_out;
};

/**
 * One move of `PlayersMovedEvent`.
 */
struct HybridPlayerMove {
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Position at the start of the tick.
     */
    HybridVec3 from;
    /**
     * Position after its movement packets.
     */
    HybridVec3 to;
};

/**
 * `PLAYERS_MOVED`: all moves of one world in one tick.
 */
struct HybridPlayersMovedEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The moves.
     */
    HybridItems_PlayerMove moves;
};

/**
 * `PLAYER_MOVE`.
 */
struct HybridPlayerMoveEvent {
    /**
     * Header; cancellable: the player is set back to `from`.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Where it was.
     */
    HybridLocation from;
    /**
     * Where it moves; changeable: the player is teleported there.
     */
    HybridLocation to;
    /**
     * What the client's packet claims (`worlds::move_flag`: `ON_GROUND`,
     * `HORIZONTAL_COLLISION`).
     */
    uint32_t flags;
};

/**
 * `PLAYER_TELEPORT`.
 */
struct HybridPlayerTeleportEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * One of `teleport_cause`.
     */
    uint32_t cause;
    /**
     * Where it is.
     */
    HybridLocation from;
    /**
     * Where it goes; changeable, also its world.
     */
    HybridLocation to;
};

/**
 * `PLAYER_INTERACT`.
 */
struct HybridInteractEvent {
    /**
     * Header; cancellable: nothing happens and the client is corrected.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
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
    HybridItemStack item;
    /**
     * The block (`USE_ON_BLOCK`, `LEFT_CLICK_BLOCK`, `PHYSICAL`).
     */
    HybridBlockPos pos;
    /**
     * The face clicked, one of `face`.
     */
    uint32_t face;
    /**
     * The block's state (`block_state::NONE` without a block).
     */
    HybridBlockState state;
    /**
     * Since 1.11. `USE_ON_BLOCK`: where on the block the cursor is, relative to its
     * corner (Bukkit's `getClickedPosition`).
     */
    HybridVec3 cursor;
    /**
     * Since 1.11. Whether `cursor` is set (only `USE_ON_BLOCK`).
     */
    HybridBool has_cursor;
};

/**
 * `PLAYER_INTERACT_ENTITY` and `PLAYER_ATTACK_ENTITY`.
 */
struct HybridInteractEntityEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * One of `hand` (the main hand for attacks).
     */
    uint32_t hand;
    /**
     * The item in that hand.
     */
    HybridItemStack item;
    /**
     * The point clicked on the entity (interactions).
     */
    HybridVec3 point;
};

/**
 * `PLAYER_DROP_ITEM` and `PLAYER_ITEM_CONSUME`.
 */
struct HybridPlayerItemEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The stack.
     */
    HybridItemStack item;
    /**
     * One of `hand` (consuming).
     */
    uint32_t hand;
    /**
     * Since 1.10. `PLAYER_DROP_ITEM`: the item entity, made but not yet in the world
     * (Bukkit's `getItemDrop`); cancelled, it goes again.
     */
    HybridUuid entity;
};

/**
 * `PLAYER_TOGGLE_SNEAK`, `PLAYER_TOGGLE_SPRINT` and `PLAYER_TOGGLE_FLIGHT`.
 */
struct HybridPlayerToggleEvent {
    /**
     * Header; cancellable for flight: the client is corrected.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Whether it starts.
     */
    HybridBool on;
};

/**
 * `PLAYER_ITEM_HELD`.
 */
struct HybridItemHeldEvent {
    /**
     * Header; cancellable: the client is set back.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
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
struct HybridKickEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The reason as a JSON text component.
     */
    HybridStr reason;
    /**
     * Replaces the reason.
     */
    const HybridTextOut *reason_out;
};

/**
 * `PLAYER_STATISTIC`.
 */
struct HybridStatisticEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The statistic as scoreboard criteria name it, e.g.
     * `minecraft.custom:minecraft.jump`.
     */
    HybridStr statistic;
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
struct HybridResourcePackEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The pack.
     */
    HybridUuid pack;
    /**
     * One of `resource_pack_status`.
     */
    uint32_t status;
};

/**
 * `PLAYER_SWAP_HANDS`.
 */
struct HybridSwapHandsEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The main hand's stack.
     */
    HybridItemStack main_hand;
    /**
     * The off hand's stack.
     */
    HybridItemStack off_hand;
};

/**
 * `PLAYER_EXP_CHANGE`.
 */
struct HybridExpChangeEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The orb.
     */
    HybridUuid orb;
    /**
     * The points; changeable.
     */
    int32_t amount;
};

/**
 * `PLAYER_LAUNCH_PROJECTILE`.
 */
struct HybridLaunchProjectileEvent {
    /**
     * Header; cancellable: the item stays.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The projectile's entity type, e.g. the key of `minecraft:snowball`.
     */
    HybridKey projectile;
};

/**
 * `PLAYER_FISH`.
 */
struct HybridFishEvent {
    /**
     * Header; cancellable: no cast, or the bobber stays without pulling or loot.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * One of `fish_state`.
     */
    uint32_t state;
    /**
     * Since 1.4. The bobber (`Uuid::NIL` when the rod is cast: it is not made yet).
     */
    HybridUuid hook;
    /**
     * Since 1.4. The entity hooked or the item caught (`Uuid::NIL` for none).
     */
    HybridUuid caught;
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
    HybridItemStack item;
};

/**
 * `PLAYER_BED_ENTER`, `PLAYER_BED_LEAVE`, `PLAYER_SPAWN_CHANGE`, `BLOCK_BREAK`,
 * `BLOCK_PLACE` and `BLOCK_FERTILIZE`.
 */
struct HybridPlayerBlockEvent {
    /**
     * Header; cancellable where the kind says so.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * The state broken, the one to be placed, the bed's.
     */
    HybridBlockState state;
    /**
     * Since 1.10. `BLOCK_PLACE`: the block it is placed against.
     */
    HybridBlockPos against;
    /**
     * Since 1.10. `BLOCK_PLACE`: the hand, one of `hand`.
     */
    uint32_t hand;
    /**
     * Since 1.10. `BLOCK_PLACE`: the item placed (before it is used up).
     */
    HybridItemStack item;
    /**
     * Since 1.34. `BLOCK_BREAK`: experience to drop, changeable.
     */
    int32_t experience;
    /**
     * Since 1.34. `BLOCK_BREAK`: drop items and fire `BLOCK_DROP`, changeable.
     */
    HybridBool drop_items;
};

/**
 * `PLAYER_DEATH`.
 */
struct HybridPlayerDeathEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The damage type that killed it.
     */
    HybridKey damage_type;
    /**
     * The entity responsible (`Uuid::NIL` for none).
     */
    HybridUuid killer;
    /**
     * The death message as a JSON text component; empty when none is shown.
     */
    HybridStr message;
    /**
     * Replaces the death message; an empty text shows none.
     */
    const HybridTextOut *message_out;
    /**
     * Whether the player keeps its inventory and experience; changeable.
     */
    HybridBool keep_inventory;
};

/**
 * `PLAYER_RESPAWN` and `PLAYER_CHANGE_WORLD`.
 */
struct HybridPlayerWorldEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The world it came from.
     */
    HybridWorldHandle from;
    /**
     * Where it is now.
     */
    HybridLocation to;
};

/**
 * `PLAYER_GAME_MODE_CHANGE`.
 */
struct HybridGameModeEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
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
struct HybridAdvancementEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The advancement, e.g. `minecraft:story/mine_stone`.
     */
    HybridStr advancement;
    /**
     * Since 1.18. `PLAYER_ADVANCEMENT_DONE`: the chat announcement as a JSON text
     * component; empty when none is shown.
     */
    HybridStr message;
    /**
     * Since 1.18. `PLAYER_ADVANCEMENT_DONE`: replaces the announcement; an empty text
     * shows none (null for the other kinds).
     */
    const HybridTextOut *message_out;
};

/**
 * `PLAYER_PLUGIN_MESSAGE`.
 */
struct HybridPluginMessageEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The channel, e.g. `myplugin:sync`.
     */
    HybridStr channel;
    /**
     * The payload.
     */
    HybridBytes data;
};

/**
 * `PLAYER_CUSTOM_CLICK`. Since 1.1.
 */
struct HybridCustomClickEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The action's id, e.g. `myplugin:confirm`.
     */
    HybridStr id;
    /**
     * The action's payload as SNBT (a dialog's inputs as a compound); empty without one.
     */
    HybridStr payload;
};

/**
 * `PLAYER_FOOD_LEVEL_CHANGE`. Since 1.3.
 */
struct HybridFoodLevelEvent {
    /**
     * Header; cancellable: the food level stays.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The new food level (may be above 20 when eating; the server clamps it);
     * changeable.
     */
    int32_t food_level;
    /**
     * The food item eaten; empty for exhaustion, the Saturation effect and cake.
     */
    HybridItemStack item;
};

/**
 * `PLAYER_BUCKET`. Since 1.3.
 */
struct HybridBucketEvent {
    /**
     * Header; cancellable: nothing changes and the client is corrected.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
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
    HybridBlockPos pos;
    /**
     * The block clicked.
     */
    HybridBlockPos clicked;
    /**
     * The face clicked, one of `face`.
     */
    uint32_t face;
    /**
     * The bucket in the hand.
     */
    HybridItemStack bucket;
    /**
     * What the hand holds afterwards; changeable (write another stack, which the
     * host copies, or change this one).
     */
    HybridItemStack result;
};

/**
 * `PLAYER_LOCALE_CHANGE`. Since 1.3.
 */
struct HybridLocaleChangeEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The new language, e.g. `en_us`.
     */
    HybridStr locale;
};

/**
 * `PLAYER_PICKUP_ARROW`. Since 1.3.
 */
struct HybridPickupArrowEvent {
    /**
     * Header; cancellable: the arrow stays.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The arrow or trident.
     */
    HybridUuid arrow;
    /**
     * The stack the player gets.
     */
    HybridItemStack item;
};

/**
 * `PLAYER_EGG_THROW`. Since 1.3.
 */
struct HybridEggThrowEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player who threw it.
     */
    HybridUuid player;
    /**
     * The egg.
     */
    HybridUuid egg;
    /**
     * Whether mobs hatch; changeable.
     */
    HybridBool hatching;
    /**
     * How many hatch; changeable.
     */
    uint32_t hatches;
    /**
     * The entity type that hatches, e.g. the key of `minecraft:chicken`; changeable
     * (another mob hatches as an adult).
     */
    HybridKey hatch_type;
};

/**
 * `PLAYER_RECIPE_BOOK_CLICK`. Since 1.3.
 */
struct HybridRecipeBookClickEvent {
    /**
     * Header; cancellable: nothing is placed.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The recipe, e.g. `minecraft:oak_planks`.
     */
    HybridStr recipe;
    /**
     * Whether as many as possible are placed (shift click); changeable.
     */
    HybridBool make_all;
};

/**
 * `PLAYER_ADVANCEMENT_CRITERION`. Since 1.3.
 */
struct HybridAdvancementCriterionEvent {
    /**
     * Header; cancellable: the criterion stays open.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The advancement, e.g. `minecraft:story/mine_stone`.
     */
    HybridStr advancement;
    /**
     * The criterion's name.
     */
    HybridStr criterion;
};

/**
 * `TAB_COMPLETE`. Since 1.30.
 */
struct HybridTabCompleteEvent {
    /**
     * Header; cancellable: the player gets no suggestions.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The whole line as typed, with its `/` for a command.
     */
    HybridStr line;
    /**
     * Where in `line` (a byte offset) the range starts that the suggestions replace;
     * changeable.
     */
    uint32_t start;
    /**
     * The suggestions of the server's command tree (with those of the plugins'
     * providers), as plain text.
     */
    HybridItems_Str suggestions;
    /**
     * Replaces the suggestions: a JSON array of strings or of
     * `{"text": ..., "tooltip": <text component>}`.
     */
    const HybridTextOut *suggestions_out;
};

/**
 * `PLAYER_EDIT_BOOK`. Since 1.30.
 */
struct HybridEditBookEvent {
    /**
     * Header; cancellable: the book stays as it was.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The inventory slot of the book (0 to 8 the hotbar, 40 the off hand).
     */
    uint32_t slot;
    /**
     * The book before.
     */
    HybridItemStack previous;
    /**
     * The book as it will be (a written book when signing).
     */
    HybridItemStack book;
    /**
     * Whether the player signs it; changeable (false: it stays a writable book with
     * the new pages).
     */
    HybridBool signing;
    /**
     * Replaces the new book (one stack: its pages and title count; its item type is
     * kept).
     */
    const HybridItemsOut *book_out;
};

/**
 * `PLAYER_HARVEST_BLOCK`. Since 1.30.
 */
struct HybridHarvestBlockEvent {
    /**
     * Header; cancellable: nothing is harvested.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The block harvested (a sweet berry bush, cave vines with glow berries).
     */
    HybridBlockPos pos;
    /**
     * The hand used, one of `hand`.
     */
    uint32_t hand;
    /**
     * What the player harvests.
     */
    HybridItems_ItemStack drops;
    /**
     * Replaces what is harvested.
     */
    const HybridItemsOut *drops_out;
};

/**
 * `PLAYER_ITEM_FRAME_CHANGE`. Since 1.30.
 */
struct HybridItemFrameChangeEvent {
    /**
     * Header; cancellable: the frame stays as it is.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The item frame.
     */
    HybridUuid frame;
    /**
     * One of `item_frame_action`.
     */
    uint32_t action;
    /**
     * The item put in, taken out or turned.
     */
    HybridItemStack item;
    /**
     * Replaces the item put in (`item_frame_action::PLACE`; one stack).
     */
    const HybridItemsOut *item_out;
};

/**
 * `COOKIE_RESPONSE`. Since 1.30.
 */
struct HybridCookieEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The cookie's key, e.g. `myplugin:session`.
     */
    HybridStr key;
    /**
     * Whether the client has the cookie.
     */
    HybridBool present;
    /**
     * Its value (empty when not present).
     */
    HybridBytes value;
};

/**
 * `PERMISSIONS_CHANGED`. Since 1.30.
 */
struct HybridPermissionsEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The node that changed.
     */
    HybridStr node;
    /**
     * One of `permission_change`.
     */
    uint32_t change;
};

/**
 * `PLAYER_PICK_BLOCK` and `PLAYER_PICK_ENTITY`. Since 1.32.
 */
struct HybridPickItemEvent {
    /**
     * Header; cancellable: nothing is picked.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * `PLAYER_PICK_BLOCK`: the block.
     */
    HybridBlockPos pos;
    /**
     * `PLAYER_PICK_ENTITY`: the entity.
     */
    HybridUuid entity;
    /**
     * The stack the player picks.
     */
    HybridItemStack item;
    /**
     * Whether the client asked for the block's or entity's data with it.
     */
    HybridBool include_data;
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
 * One suggestion entry of `AsyncPlayerSendSuggestionsEvent`. Since 1.35.
 */
struct HybridSuggestionEntry {
    /**
     * The suggestion text.
     */
    HybridStr text;
    /**
     * Optional tooltip (`tooltip.text` empty when none).
     */
    HybridText tooltip;
};

/**
 * `PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS`. Since 1.35.
 */
struct HybridAsyncPlayerSendSuggestionsEvent {
    /**
     * Header; cancellable: no suggestions are sent to the client.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The command input buffer sent by the client.
     */
    HybridStr buffer;
    /**
     * Start offset of the Brigadier `StringRange`; changeable.
     */
    uint32_t start;
    /**
     * Length of the Brigadier `StringRange`; changeable.
     */
    uint32_t length;
    /**
     * The initial `(text, tooltip)` entries.
     */
    HybridItems_SuggestionEntry entries;
    /**
     * Replaces the suggestions: a JSON array of strings or of
     * `{"text": ..., "tooltip": <text component>}`.
     */
    const HybridTextOut *suggestions_out;
};

/**
 * `PAPER_PLAYER_FLOWER_POT_MANIPULATE`. Since 1.35.
 */
struct HybridPlayerFlowerPotManipulateEvent {
    /**
     * Header; cancellable: the flower pot and player item stay unchanged.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The flower pot block position.
     */
    HybridBlockPos pos;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The item put into or taken out of the pot, as SNBT.
     */
    HybridStr item_snbt;
    /**
     * Non-zero when placing an item into the pot, zero when taking one out.
     */
    HybridBool placing;
};

/**
 * `ENTITY_DAMAGE`.
 */
struct HybridEntityDamageEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The damage type.
     */
    HybridKey damage_type;
    /**
     * The damage after armour-independent scaling; changeable.
     */
    float amount;
    /**
     * The entity responsible (the shooter of a projectile; `Uuid::NIL` for none).
     */
    HybridUuid attacker;
    /**
     * The entity that hit directly (the projectile; `Uuid::NIL` for none).
     */
    HybridUuid direct;
    /**
     * Since 1.21. The damage protection of the entity's enchanted equipment against
     * this damage (`EnchantmentHelper.getDamageProtection`, before the cap of 20); 0
     * for none or damage that bypasses enchantments. Chance conditions of an
     * enchantment's effect count as met.
     */
    float protection;
};

/**
 * `ENTITY_DEATH`.
 */
struct HybridEntityDeathEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The damage type that killed it.
     */
    HybridKey damage_type;
    /**
     * The entity responsible (`Uuid::NIL` for none).
     */
    HybridUuid killer;
};

/**
 * `ENTITY_SPAWN`.
 */
struct HybridEntitySpawnEvent {
    /**
     * Header; cancellable: it is not added.
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * One of `spawn_reason`.
     */
    uint32_t reason;
    /**
     * Where.
     */
    HybridLocation at;
    /**
     * The parent or spawner entity, `Uuid::NIL` for none.
     */
    HybridUuid parent;
};

/**
 * `ENTITY_DROPS`.
 */
struct HybridEntityDropsEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The killer (`Uuid::NIL` for none).
     */
    HybridUuid killer;
    /**
     * The damage type.
     */
    HybridKey damage_type;
    /**
     * The drops (a player's: its inventory).
     */
    HybridItems_ItemStack drops;
    /**
     * Replaces the drops (none for no drops).
     */
    const HybridItemsOut *drops_out;
    /**
     * The experience; changeable.
     */
    int32_t experience;
};

/**
 * `ENTITY_TARGET`.
 */
struct HybridEntityTargetEvent {
    /**
     * Header; cancellable: it keeps its target.
     */
    HybridEventHeader header;
    /**
     * The mob.
     */
    HybridUuid entity;
    /**
     * The new target, `Uuid::NIL` when it forgets it.
     */
    HybridUuid target;
    /**
     * One of `target_reason`.
     */
    uint32_t reason;
};

/**
 * `ENTITY_EXPLODE`.
 */
struct HybridExplodeEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * Its source entity, `Uuid::NIL` for a block.
     */
    HybridUuid source;
    /**
     * The block that exploded (a bed or respawn anchor), when the source is no entity.
     */
    HybridBlockPos source_pos;
    /**
     * That block's state, `block_state::NONE` for an entity source.
     */
    HybridBlockState source_state;
    /**
     * The centre.
     */
    HybridVec3 center;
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
    HybridItems_BlockPos blocks;
    /**
     * One byte per entry of `blocks`, 1 at the start: a handler sets an entry to 0 to
     * keep that block.
     */
    HybridItemsMut_u8 destroy;
};

/**
 * `ENTITY_PICKUP_ITEM`.
 */
struct HybridPickupEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The entity that picks up (a player or a mob).
     */
    HybridUuid entity;
    /**
     * The item, arrow or trident entity.
     */
    HybridUuid item_entity;
    /**
     * The stack.
     */
    HybridItemStack item;
    /**
     * How many it takes.
     */
    uint32_t count;
};

/**
 * `ENTITY_TAME`.
 */
struct HybridTameEvent {
    /**
     * Header; cancellable: the attempt fails.
     */
    HybridEventHeader header;
    /**
     * The animal.
     */
    HybridUuid entity;
    /**
     * The new owner.
     */
    HybridUuid owner;
};

/**
 * `ENTITY_BREED`.
 */
struct HybridBreedEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The child (not yet added).
     */
    HybridUuid child;
    /**
     * One parent.
     */
    HybridUuid mother;
    /**
     * The other parent.
     */
    HybridUuid father;
    /**
     * The player who bred them (`Uuid::NIL` for none).
     */
    HybridUuid breeder;
    /**
     * The experience; changeable.
     */
    int32_t experience;
};

/**
 * `ENTITY_PORTAL`.
 */
struct HybridPortalEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The entity (players too).
     */
    HybridUuid entity;
    /**
     * One of `portal_kind`.
     */
    uint32_t portal;
    /**
     * Where it is.
     */
    HybridLocation from;
    /**
     * The destination; changeable, also its world.
     */
    HybridLocation to;
};

/**
 * `ENTITY_TRANSFORM`.
 */
struct HybridTransformEvent {
    /**
     * Header; cancellable: it stays.
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The new entity.
     */
    HybridUuid new_entity;
    /**
     * The new type.
     */
    HybridKey new_kind;
    /**
     * One of `transform_reason`.
     */
    uint32_t reason;
};

/**
 * `ENTITY_RESURRECT`.
 */
struct HybridEntityEvent {
    /**
     * Header; cancellable where the kind says so.
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
};

/**
 * `SHEEP_DYE_WOOL`.
 */
struct HybridSheepDyeEvent {
    /**
     * Header; cancellable: the dye stays.
     */
    HybridEventHeader header;
    /**
     * The sheep.
     */
    HybridUuid entity;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The dye colour, e.g. `lime`.
     */
    HybridStr color;
};

/**
 * `ENTITY_DROP_ITEM`.
 */
struct HybridEntityDropItemEvent {
    /**
     * Header; cancellable: nothing drops.
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The item type.
     */
    HybridKey item;
    /**
     * Since 1.32. The item entity, made but not yet in the world (Bukkit's
     * `getItemDrop`; its stack is the drop); cancelled, it goes again.
     */
    HybridUuid drop;
};

/**
 * `ENTITY_ATTRIBUTE_CHANGE` (not for the transient modifiers of effects and
 * equipment).
 */
struct HybridAttributeChangeEvent {
    /**
     * Header; cancellable: the command fails.
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The attribute.
     */
    HybridKey attribute;
    /**
     * One of `attribute_change`.
     */
    uint32_t change;
    /**
     * The modifier id (empty for the base value).
     */
    HybridStr modifier;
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
struct HybridProjectileLaunchEvent {
    /**
     * Header; cancellable: it is removed.
     */
    HybridEventHeader header;
    /**
     * The projectile.
     */
    HybridUuid projectile;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * Its shooter (`Uuid::NIL` for none).
     */
    HybridUuid shooter;
};

/**
 * `PROJECTILE_HIT`.
 */
struct HybridProjectileHitEvent {
    /**
     * Header; cancellable: the hit is ignored.
     */
    HybridEventHeader header;
    /**
     * The projectile.
     */
    HybridUuid projectile;
    /**
     * Its shooter (`Uuid::NIL` for none).
     */
    HybridUuid shooter;
    /**
     * The entity hit (`Uuid::NIL` for a block).
     */
    HybridUuid entity;
    /**
     * The block hit.
     */
    HybridBlockPos pos;
    /**
     * Its state (`block_state::NONE` for an entity hit).
     */
    HybridBlockState state;
    /**
     * The face hit, one of `face`.
     */
    uint32_t face;
};

/**
 * `VEHICLE_ENTER` and `VEHICLE_EXIT`.
 */
struct HybridVehicleEvent {
    /**
     * Header; cancellable where the kind says so.
     */
    HybridEventHeader header;
    /**
     * The passenger.
     */
    HybridUuid passenger;
    /**
     * The vehicle.
     */
    HybridUuid vehicle;
};

/**
 * `ENTITY_REGAIN_HEALTH`. Since 1.3.
 */
struct HybridRegainHealthEvent {
    /**
     * Header; cancellable: no health is regained.
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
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
    HybridBool fast;
};

/**
 * `ENTITY_COMBUST`. Since 1.3.
 */
struct HybridCombustEvent {
    /**
     * Header; cancellable: the entity does not catch fire.
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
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
    HybridUuid combuster;
    /**
     * The block that sets it on fire (for the cause block).
     */
    HybridBlockPos pos;
};

/**
 * `ENTITY_SHOOT_BOW`. Since 1.3.
 */
struct HybridShootBowEvent {
    /**
     * Header; cancellable: no projectile, the ammunition stays.
     */
    HybridEventHeader header;
    /**
     * The shooter.
     */
    HybridUuid shooter;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The bow or crossbow.
     */
    HybridItemStack bow;
    /**
     * The ammunition shot.
     */
    HybridItemStack consumable;
    /**
     * The projectile (not in the world yet).
     */
    HybridUuid projectile;
    /**
     * Its type.
     */
    HybridKey projectile_kind;
    /**
     * The hand holding the bow (`hand`).
     */
    uint32_t hand;
    /**
     * The force: a bow's draw (0 to 1), a crossbow's projectile speed.
     */
    float force;
};

/**
 * `ENTITY_CHANGE_BLOCK`. Since 1.3.
 */
struct HybridChangeBlockEvent {
    /**
     * Header; cancellable: the block stays.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * The state the block is about to get.
     */
    HybridBlockState state;
};

/**
 * `POTION_SPLASH`. Since 1.3.
 */
struct HybridPotionSplashEvent {
    /**
     * Header; cancellable: no effects are applied (the potion breaks anyway).
     */
    HybridEventHeader header;
    /**
     * The potion.
     */
    HybridUuid potion;
    /**
     * Its thrower (`Uuid::NIL` for none).
     */
    HybridUuid shooter;
    /**
     * The entities in reach.
     */
    HybridItems_Uuid entities;
    /**
     * Their intensities (0 to 1) in the order of `entities`; changeable (0 leaves the
     * entity out).
     */
    HybridItemsMut_f64 intensities;
};

/**
 * Since 1.8. A slot of an `EquipmentChangeEvent`.
 */
struct HybridEquipmentChange {
    /**
     * The slot (`equipment_slot`).
     */
    uint32_t slot;
    /**
     * The stack before.
     */
    HybridItemStack old_item;
    /**
     * The stack now.
     */
    HybridItemStack new_item;
};

/**
 * Since 1.8. `EQUIPMENT_CHANGE`.
 */
struct HybridEquipmentChangeEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The living entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The slots that changed, in `EquipmentSlot` order.
     */
    HybridItems_EquipmentChange changes;
};

/**
 * `ENTITY_EXHAUSTION`. Since 1.4.
 */
struct HybridExhaustionEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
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
struct HybridItemDamageEvent {
    /**
     * Header; cancellable: the item keeps its durability.
     */
    HybridEventHeader header;
    /**
     * The entity holding or wearing it.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The item.
     */
    HybridItemStack item;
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
struct HybridEntityItemEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The item (before it broke).
     */
    HybridItemStack item;
};

/**
 * `PLAYER_ITEM_MEND`. Since 1.4.
 */
struct HybridItemMendEvent {
    /**
     * Header; cancellable: the experience goes to the player instead.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The item.
     */
    HybridItemStack item;
    /**
     * The equipment slot, one of `players::equipment_slot`.
     */
    uint32_t slot;
    /**
     * The orb.
     */
    HybridUuid orb;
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
struct HybridLevelChangeEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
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
struct HybridEntityToggleEvent {
    /**
     * Header; cancellable: nothing changes.
     */
    HybridEventHeader header;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * One of `toggle_kind`.
     */
    uint32_t toggle;
    /**
     * Whether it starts.
     */
    HybridBool on;
};

/**
 * `ENTITY_MERGE`. Since 1.4.
 */
struct HybridMergeEvent {
    /**
     * Header; cancellable: both stay.
     */
    HybridEventHeader header;
    /**
     * The item or orb that merges into the other and goes.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The one that stays.
     */
    HybridUuid target;
};

/**
 * `PRE_CREATURE_SPAWN`. Since 1.4.
 */
struct HybridPreSpawnEvent {
    /**
     * Header; cancellable: no mob is made.
     */
    HybridEventHeader header;
    /**
     * The mob's type.
     */
    HybridKey kind;
    /**
     * Where.
     */
    HybridLocation at;
    /**
     * One of `spawn_reason`.
     */
    uint32_t reason;
    /**
     * The spawner (`spawn_reason::SPAWNER` only).
     */
    HybridBlockPos spawner;
    /**
     * When cancelled: whether the spawner or the spawn cycle stops trying this tick;
     * changeable.
     */
    HybridBool abort;
};

/**
 * `ENTITY_POTION_EFFECT`. Since 1.4.
 */
struct HybridPotionEffectEvent {
    /**
     * Header; cancellable: nothing changes.
     */
    HybridEventHeader header;
    /**
     * The living entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The effect, e.g. the key of `minecraft:speed`.
     */
    HybridKey effect;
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
    HybridUuid source;
    /**
     * Whether there was an effect before; the `old_` fields are 0 otherwise.
     */
    HybridBool had_old;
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
    HybridBool has_new;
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
    HybridBool replace;
};

/**
 * `GAMEPLAY_ACTION`, `ENTITY_AIR_CHANGE`, `ENTITY_WORLD_CHANGE`. Since 1.4. One record for the smaller actions of entities;
 * `Self::action` says which and which fields it fills (the others are empty).
 */
struct HybridActionEvent {
    /**
     * Header; cancellable where the action says so.
     */
    HybridEventHeader header;
    /**
     * One of `gameplay_action`.
     */
    uint32_t action;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * A second entity (`Uuid::NIL` for none).
     */
    HybridUuid other;
    /**
     * Its type.
     */
    HybridKey other_kind;
    /**
     * A third entity (`Uuid::NIL` for none).
     */
    HybridUuid holder;
    /**
     * A code of the action.
     */
    uint32_t cause;
    /**
     * An identifier of the action.
     */
    HybridKey key;
    /**
     * An item.
     */
    HybridItemStack item;
    /**
     * A second item.
     */
    HybridItemStack other_item;
    /**
     * A block.
     */
    HybridBlockPos pos;
    /**
     * Where from.
     */
    HybridLocation from;
    /**
     * Where to, or a vector as its position; changeable where the action says so.
     */
    HybridLocation to;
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
struct HybridBlockDropEvent {
    /**
     * Header; cancellable: nothing drops.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * Who broke it (`Uuid::NIL` for none).
     */
    HybridUuid player;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * The broken state.
     */
    HybridBlockState state;
    /**
     * The drops.
     */
    HybridItems_ItemStack drops;
    /**
     * Replaces the drops.
     */
    const HybridItemsOut *drops_out;
    /**
     * The experience; changeable.
     */
    int32_t experience;
    /**
     * Since 1.34. The block entity before a player removed it, as SNBT, or empty.
     */
    HybridStr block_entity;
};

/**
 * `BLOCK_GROW`, `BLOCK_FORM`, `BLOCK_SPREAD`, `BLOCK_FADE`, `LEAVES_DECAY` and
 * `BLOCK_BURN`.
 */
struct HybridBlockChangeEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Its state now.
     */
    HybridBlockState old_state;
    /**
     * The state it gets (`block_state::NONE` for leaves that decay and burnt blocks:
     * they become air).
     */
    HybridBlockState new_state;
};

/**
 * `BLOCK_FLUID_FLOW`.
 */
struct HybridFluidFlowEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block the fluid flows from.
     */
    HybridBlockPos from;
    /**
     * The block it flows into.
     */
    HybridBlockPos pos;
    /**
     * That block's state now.
     */
    HybridBlockState old_state;
    /**
     * The state it gets.
     */
    HybridBlockState new_state;
};

/**
 * `BLOCK_IGNITE`.
 */
struct HybridIgniteEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The fire's block.
     */
    HybridBlockPos pos;
    /**
     * One of `ignite_cause`.
     */
    uint32_t cause;
    /**
     * The entity that caused it (`Uuid::NIL` when unknown).
     */
    HybridUuid entity;
    /**
     * The player that caused it (`Uuid::NIL` when unknown).
     */
    HybridUuid player;
};

/**
 * `STRUCTURE_GROW`.
 */
struct HybridStructureGrowEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The sapling or mushroom.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The player when bone meal did it (`Uuid::NIL` otherwise).
     */
    HybridUuid player;
};

/**
 * `BLOCK_PISTON`.
 */
struct HybridPistonEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The piston.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * Whether it extends (else it retracts).
     */
    HybridBool extending;
    /**
     * Its facing, one of `face`.
     */
    uint32_t facing;
    /**
     * The blocks it moves.
     */
    HybridItems_BlockPos moved;
    /**
     * The blocks it breaks.
     */
    HybridItems_BlockPos broken;
};

/**
 * `SIGN_CHANGE`.
 */
struct HybridSignChangeEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The sign.
     */
    HybridBlockPos pos;
    /**
     * Whether the front side changes (else the back).
     */
    HybridBool front;
    /**
     * The four lines as plain text.
     */
    HybridItems_Str lines;
    /**
     * Replaces the lines: a JSON array of four texts (strings or components).
     */
    const HybridTextOut *lines_out;
};

/**
 * `BLOCK_DISPENSE`.
 */
struct HybridDispenseEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The dispenser or dropper.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The stack it dispenses; changeable.
     */
    HybridItemStack item;
};

/**
 * `BLOCK_REDSTONE`.
 */
struct HybridRedstoneEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The component.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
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
struct HybridNotePlayEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The note block.
     */
    HybridBlockPos pos;
    /**
     * Its instrument as the block state names it, e.g. `harp`.
     */
    HybridStr instrument;
    /**
     * The note (0 to 24); changeable.
     */
    int32_t note;
};

/**
 * `BELL_RING`.
 */
struct HybridBellRingEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The bell.
     */
    HybridBlockPos pos;
    /**
     * The side it was hit on, one of `face`.
     */
    uint32_t face;
    /**
     * Who rang it (`Uuid::NIL` for redstone).
     */
    HybridUuid entity;
};

/**
 * `BELL_RESONATE`.
 */
struct HybridBellResonateEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The bell.
     */
    HybridBlockPos pos;
    /**
     * The raiders it reveals.
     */
    HybridItems_Uuid raiders;
    /**
     * Per raider: 1 reveals it; a handler sets 0 to keep it hidden.
     */
    HybridItemsMut_Bool reveal;
};

/**
 * `TNT_PRIME`.
 */
struct HybridTntPrimeEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The TNT.
     */
    HybridBlockPos pos;
    /**
     * One of `tnt_cause`.
     */
    uint32_t cause;
    /**
     * The entity that primed it (`Uuid::NIL` for none).
     */
    HybridUuid entity;
    /**
     * Whether `source` is set.
     */
    HybridBool has_source;
    /**
     * The block that primed it: the fire, the redstone source or the dispenser.
     */
    HybridBlockPos source;
};

/**
 * `SPONGE_ABSORB`.
 */
struct HybridSpongeAbsorbEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The sponge.
     */
    HybridBlockPos pos;
    /**
     * The water blocks it takes.
     */
    HybridItems_BlockPos blocks;
    /**
     * Per block: 1 takes it; a handler sets 0 to leave it.
     */
    HybridItemsMut_Bool keep;
};

/**
 * `CAULDRON_LEVEL_CHANGE`.
 */
struct HybridCauldronEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The cauldron.
     */
    HybridBlockPos pos;
    /**
     * Its state now.
     */
    HybridBlockState old_state;
    /**
     * The state it gets; changeable.
     */
    HybridBlockState new_state;
    /**
     * The entity behind it (`Uuid::NIL` for none).
     */
    HybridUuid entity;
    /**
     * One of `cauldron_reason`.
     */
    uint32_t reason;
};

/**
 * `BLOCK_PHYSICS`.
 */
struct HybridPhysicsEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block that reacts.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The block that changed next to it.
     */
    HybridBlockPos source;
    /**
     * That block's state.
     */
    HybridBlockState source_state;
};

/**
 * `BLOCK_PHYSICS_BATCH`. Since 1.29. The `BLOCK_PHYSICS` events of one block change's
 * neighbours, in the order the single events would fire, for a handler with
 * `subscribe_flag::BATCH`. Each entry is one
 * event; the world does not change between them.
 */
struct HybridPhysicsBatchEvent {
    /**
     * Header; `cancelled` is unused and stays 0: each entry has its own.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The state of the block that changed (the `source_state` of every entry).
     */
    HybridBlockState source_state;
    /**
     * The events (at least 2); valid only during the call.
     */
    HybridItemsMut_PhysicsEntry entries;
};

/**
 * One event of a `PhysicsBatchEvent`. Since 1.29.
 */
struct HybridPhysicsEntry {
    /**
     * The block that reacts.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The block that changed next to it.
     */
    HybridBlockPos source;
    /**
     * Cancelled (in: 0; out: the handlers' decision): it keeps its state.
     */
    uint32_t cancelled;
};

/**
 * `BLOCK_DAMAGE` and `BLOCK_DAMAGE_ABORT`.
 */
struct HybridBlockDamageEvent {
    /**
     * Header; cancellable (`BLOCK_DAMAGE`).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The side it is hit on, one of `face`.
     */
    uint32_t face;
    /**
     * The player's item.
     */
    HybridItemStack item;
    /**
     * Whether it breaks at once; changeable (`BLOCK_DAMAGE`).
     */
    HybridBool insta_break;
};

/**
 * `BLOCK_CAN_BUILD`.
 */
struct HybridCanBuildEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player (`Uuid::NIL` for none).
     */
    HybridUuid player;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * The state to place.
     */
    HybridBlockState state;
    /**
     * The hand, one of `hand`.
     */
    uint32_t hand;
    /**
     * Whether it may be placed; changeable.
     */
    HybridBool buildable;
};

/**
 * `BLOCK_DISPENSE_ARMOR` and `BLOCK_SHEAR_ENTITY`.
 */
struct HybridDispenseEntityEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The dispenser.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The armor or the shears.
     */
    HybridItemStack item;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * What shearing drops.
     */
    HybridItems_ItemStack drops;
    /**
     * Replaces the drops.
     */
    const HybridItemsOut *drops_out;
};

/**
 * `BLOCK_DISPENSE_LOOT` and `LOOT_GENERATE`.
 */
struct HybridLootEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block (trial spawner, vault, container).
     */
    HybridBlockPos pos;
    /**
     * The container entity, e.g. a chest minecart (`Uuid::NIL` for a block).
     */
    HybridUuid entity;
    /**
     * The player behind it (`Uuid::NIL` for none).
     */
    HybridUuid player;
    /**
     * The loot table, e.g. `minecraft:chests/simple_dungeon`.
     */
    HybridStr loot_table;
    /**
     * The loot.
     */
    HybridItems_ItemStack drops;
    /**
     * Replaces the loot.
     */
    const HybridItemsOut *drops_out;
};

/**
 * `GENERIC_GAME_EVENT`.
 */
struct HybridGameSignalEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The game event, e.g. `minecraft:step`.
     */
    HybridKey event;
    /**
     * Where it happened.
     */
    HybridVec3 at;
    /**
     * The entity behind it (`Uuid::NIL` for none).
     */
    HybridUuid entity;
    /**
     * How far it reaches in blocks; changeable (`GENERIC_GAME_EVENT`).
     */
    int32_t radius;
};

/**
 * `ENTITY_BLOCK_FORM`.
 */
struct HybridEntityBlockFormEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Its state now.
     */
    HybridBlockState old_state;
    /**
     * The state it gets.
     */
    HybridBlockState new_state;
    /**
     * The entity.
     */
    HybridUuid entity;
};

/**
 * `SCULK_BLOOM`.
 */
struct HybridSculkBloomEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The catalyst.
     */
    HybridBlockPos pos;
    /**
     * The charge it spreads; changeable.
     */
    int32_t charge;
};

/**
 * `VAULT_DISPLAY_ITEM`.
 */
struct HybridBlockItemEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The item; changeable.
     */
    HybridItemStack item;
};

/**
 * `VAULT_CHANGE_STATE`.
 */
struct HybridPlayerBlockChangeEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player behind it (`Uuid::NIL` for none).
     */
    HybridUuid player;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Its state now.
     */
    HybridBlockState old_state;
    /**
     * The state it gets.
     */
    HybridBlockState new_state;
};

/**
 * `BEACON_APPLY_EFFECT`.
 */
struct HybridBeaconApplyEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The beacon.
     */
    HybridBlockPos pos;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The effect.
     */
    HybridKey effect;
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
    HybridBool primary;
};

/**
 * `BLOCK_BREAK_BLOCK`.
 */
struct HybridBlockBreakBlockEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The broken block.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The block that broke it.
     */
    HybridBlockPos source;
    /**
     * The drops.
     */
    HybridItems_ItemStack drops;
    /**
     * Replaces the drops.
     */
    const HybridItemsOut *drops_out;
};

/**
 * `BLOCK_BREAK_PROGRESS`.
 */
struct HybridBreakProgressEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Who breaks it.
     */
    HybridUuid entity;
    /**
     * The progress (0 to 1).
     */
    float progress;
};

/**
 * `BLOCK_PRE_DISPENSE`.
 */
struct HybridPreDispenseEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The dispenser or dropper.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The stack in the slot.
     */
    HybridItemStack item;
    /**
     * The slot.
     */
    int32_t slot;
};

/**
 * `PLAYER_SHEAR_BLOCK`.
 */
struct HybridShearBlockEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The shears.
     */
    HybridItemStack item;
    /**
     * The hand, one of `hand`.
     */
    uint32_t hand;
    /**
     * The drops.
     */
    HybridItems_ItemStack drops;
    /**
     * Replaces the drops.
     */
    const HybridItemsOut *drops_out;
};

/**
 * `TARGET_HIT`.
 */
struct HybridTargetHitEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The target block.
     */
    HybridBlockPos pos;
    /**
     * The projectile.
     */
    HybridUuid projectile;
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
struct HybridBlockDestroyEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState old_state;
    /**
     * The state it gets.
     */
    HybridBlockState new_state;
    /**
     * Whether it drops; changeable.
     */
    HybridBool drops;
    /**
     * Whether the break effect plays; changeable.
     */
    HybridBool effect;
};

/**
 * `COMPOST_ITEM`.
 */
struct HybridCompostEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The composter.
     */
    HybridBlockPos pos;
    /**
     * The villager (`Uuid::NIL` for a hopper).
     */
    HybridUuid entity;
    /**
     * The item.
     */
    HybridItemStack item;
    /**
     * Whether the level rises; changeable.
     */
    HybridBool raise;
};

/**
 * `BLOCK_RECEIVE_GAME_EVENT`. Since 1.3.
 */
struct HybridBlockGameEvent {
    /**
     * Header; cancellable: the block ignores the game event.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The listening block.
     */
    HybridBlockPos pos;
    /**
     * The game event, e.g. the key of `minecraft:step`.
     */
    HybridKey event;
    /**
     * The entity that caused it (zero for none).
     */
    HybridUuid source;
};

/**
 * `INVENTORY_OPEN` and `INVENTORY_CLOSE`.
 */
struct HybridMenuEvent {
    /**
     * Header; cancellable for opening.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The menu type, e.g. `minecraft:generic_9x3`.
     */
    HybridStr menu_type;
    /**
     * The container id.
     */
    uint32_t container;
    /**
     * The title as a JSON text component.
     */
    HybridStr title;
    /**
     * The block that opened it.
     */
    HybridBlockPos pos;
    /**
     * Whether a block opened it.
     */
    HybridBool has_pos;
    /**
     * Bits of `menu_flag`.
     */
    uint32_t flags;
};

/**
 * `INVENTORY_CLICK`.
 */
struct HybridClickEvent {
    /**
     * Header; cancellable: nothing changes and the client is corrected.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The menu type (`minecraft:inventory` for its own).
     */
    HybridStr menu_type;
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
    HybridItemStack item;
    /**
     * The cursor's stack.
     */
    HybridItemStack cursor;
    /**
     * Bits of `menu_flag`.
     */
    uint32_t flags;
};

/**
 * `INVENTORY_DRAG`.
 */
struct HybridDragEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The menu type.
     */
    HybridStr menu_type;
    /**
     * The slots.
     */
    HybridItems_i32 slots;
    /**
     * One of `drag_type`.
     */
    uint32_t drag;
    /**
     * The cursor's stack.
     */
    HybridItemStack cursor;
    /**
     * Bits of `menu_flag`.
     */
    uint32_t flags;
};

/**
 * `CRAFT_PREPARE`.
 */
struct HybridCraftPrepareEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The recipe, empty for none.
     */
    HybridStr recipe;
    /**
     * The result; changeable (write another stack, which the host copies, or change
     * this one).
     */
    HybridItemStack result;
};

/**
 * `CRAFT_ITEM`.
 */
struct HybridCraftEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The recipe.
     */
    HybridStr recipe;
    /**
     * The result.
     */
    HybridItemStack result;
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
struct HybridAnvilPrepareEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The result; changeable.
     */
    HybridItemStack result;
    /**
     * The level cost; changeable.
     */
    int32_t cost;
    /**
     * The new name.
     */
    HybridStr name;
};

/**
 * `FURNACE_SMELT`.
 */
struct HybridSmeltEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The furnace.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The input.
     */
    HybridItemStack input;
    /**
     * The result; changeable.
     */
    HybridItemStack result;
};

/**
 * `FURNACE_BURN`.
 */
struct HybridFuelBurnEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The furnace.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The fuel.
     */
    HybridItemStack fuel;
    /**
     * The burn time in ticks; changeable.
     */
    int32_t burn_ticks;
};

/**
 * `FURNACE_EXTRACT`.
 */
struct HybridFurnaceExtractEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The furnace.
     */
    HybridBlockPos pos;
    /**
     * The stack taken.
     */
    HybridItemStack item;
    /**
     * The experience; changeable.
     */
    int32_t experience;
};

/**
 * `INVENTORY_MOVE_ITEM`.
 */
struct HybridItemMoveEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The source container's centre.
     */
    HybridVec3 from;
    /**
     * The target container's centre.
     */
    HybridVec3 to;
    /**
     * The hopper minecart (`Uuid::NIL` for a hopper).
     */
    HybridUuid minecart;
    /**
     * The stack moved.
     */
    HybridItemStack item;
};

/**
 * `ENCHANT_ITEM`.
 */
struct HybridEnchantEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The enchanting table.
     */
    HybridBlockPos pos;
    /**
     * The item.
     */
    HybridItemStack item;
    /**
     * The level cost.
     */
    int32_t cost;
    /**
     * The enchantments as SNBT.
     */
    HybridStr enchantments;
};

/**
 * `BREW`.
 */
struct HybridBrewEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The brewing stand.
     */
    HybridBlockPos pos;
    /**
     * The results.
     */
    HybridItems_ItemStack results;
    /**
     * Replaces the results.
     */
    const HybridItemsOut *results_out;
};

/**
 * Since 1.5. `PREPARE_RESULT`.
 */
struct HybridResultPrepareEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The menu type, e.g. `minecraft:smithing`.
     */
    HybridStr menu_type;
    /**
     * The result; changeable (write another stack, which the host copies, or change
     * this one).
     */
    HybridItemStack result;
};

/**
 * One offer of an enchanting table (`EnchantPrepareEvent::offers`).
 */
struct HybridEnchantOffer {
    /**
     * The enchantment shown as a hint (`key::NONE` for no offer).
     */
    HybridKey enchantment;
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
struct HybridEnchantPrepareEvent {
    /**
     * Header; cancellable: no offers.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The enchanting table.
     */
    HybridBlockPos pos;
    /**
     * The item.
     */
    HybridItemStack item;
    /**
     * The bookshelves around the table (at most 15).
     */
    int32_t bonus;
    /**
     * The three offers; changeable in place.
     */
    HybridItemsMut_EnchantOffer offers;
};

/**
 * Since 1.5. `FURNACE_START_SMELT`, `CAMPFIRE_START` and `BREWING_START`.
 */
struct HybridCookStartEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The block.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The item it starts on (a brewing stand's ingredient).
     */
    HybridItemStack input;
    /**
     * The recipe, empty for brewing.
     */
    HybridStr recipe;
    /**
     * The ticks it takes; changeable.
     */
    int32_t ticks;
};

/**
 * Since 1.5. `BREWING_FUEL`.
 */
struct HybridBrewFuelEvent {
    /**
     * Header; cancellable: the fuel stays.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The brewing stand.
     */
    HybridBlockPos pos;
    /**
     * The fuel.
     */
    HybridItemStack fuel;
    /**
     * The brews it gives; changeable.
     */
    int32_t power;
    /**
     * Whether the fuel is used up; changeable.
     */
    HybridBool consume;
};

/**
 * Since 1.5. `INVENTORY_PICKUP_ITEM`.
 */
struct HybridContainerPickupEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The hopper's centre or the hopper minecart's position.
     */
    HybridVec3 pos;
    /**
     * The hopper minecart (`Uuid::NIL` for a hopper).
     */
    HybridUuid minecart;
    /**
     * The item entity.
     */
    HybridUuid entity;
    /**
     * Its stack.
     */
    HybridItemStack item;
};

/**
 * Since 1.5. `HOPPER_SEARCH`.
 */
struct HybridHopperSearchEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The hopper.
     */
    HybridBlockPos pos;
    /**
     * The block searched; changeable: the container of another block is used.
     */
    HybridBlockPos search;
    /**
     * Bits of `hopper_search`; `hopper_search::FOUND` is changeable.
     */
    uint32_t flags;
};

/**
 * Since 1.5. `CRAFTER_CRAFT`.
 */
struct HybridCrafterCraftEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The crafter.
     */
    HybridBlockPos pos;
    /**
     * The recipe.
     */
    HybridStr recipe;
    /**
     * The result; changeable.
     */
    HybridItemStack result;
};

/**
 * Since 1.5. `INVENTORY_CREATIVE`.
 */
struct HybridCreativeSlotEvent {
    /**
     * Header; cancellable: the client is corrected.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The slot of the inventory menu (-1 drops the stack).
     */
    int32_t slot;
    /**
     * The stack; changeable.
     */
    HybridItemStack item;
};

/**
 * Since 1.5. `TRADE_SELECT`.
 */
struct HybridTradeSelectEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The merchant (`Uuid::NIL` for a plugin's merchant).
     */
    HybridUuid merchant;
    /**
     * The trade's index.
     */
    int32_t index;
};

/**
 * Since 1.5. `PLAYER_TRADE`.
 */
struct HybridPlayerTradeEvent {
    /**
     * Header; cancellable: nothing is traded.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The merchant.
     */
    HybridUuid merchant;
    /**
     * The trade's index.
     */
    int32_t index;
    /**
     * The trade as Vanilla's offer SNBT (`buy`, `buyB`, `sell`, `uses`, `maxUses`,
     * `rewardExp`, `xp`, `priceMultiplier`, `specialPrice`, `demand`).
     */
    HybridStr trade;
    /**
     * Whether the trade gives experience; changeable.
     */
    HybridBool reward_exp;
    /**
     * Whether the trade counts as a use; changeable.
     */
    HybridBool increase_uses;
};

/**
 * Since 1.5. `VILLAGER_ACQUIRE_TRADE` and `VILLAGER_REPLENISH_TRADE`.
 */
struct HybridTradeEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The merchant.
     */
    HybridUuid merchant;
    /**
     * Its type.
     */
    HybridKey kind;
    /**
     * The trade's index (the next one for a new trade).
     */
    int32_t index;
    /**
     * The trade as Vanilla's offer SNBT (`PlayerTradeEvent::trade`).
     */
    HybridStr trade;
    /**
     * Replaces the trade (offer SNBT).
     */
    const HybridTextOut *trade_out;
};

/**
 * Since 1.5. `INVENTORY_SLOT_CHANGE` and `ARMOR_CHANGE`.
 */
struct HybridSlotChangeEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The slot of the inventory menu (armour: 5 head to 8 feet).
     */
    int32_t slot;
    /**
     * The stack before.
     */
    HybridItemStack old_item;
    /**
     * The stack now.
     */
    HybridItemStack new_item;
    /**
     * Whether the change triggers advancements (`INVENTORY_SLOT_CHANGE`); changeable.
     */
    HybridBool advancements;
};

/**
 * Since 1.5. `RECIPE_DISCOVER`.
 */
struct HybridRecipeDiscoverEvent {
    /**
     * Header; cancellable: the recipe stays locked.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The recipe.
     */
    HybridStr recipe;
    /**
     * Whether the client shows a toast; changeable.
     */
    HybridBool notify;
};

/**
 * Since 1.5. `MENU_SELECT`.
 */
struct HybridMenuSelectEvent {
    /**
     * Header; cancellable: the selection stays.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The menu type (`minecraft:stonecutter` or `minecraft:loom`).
     */
    HybridStr menu_type;
    /**
     * The index selected.
     */
    int32_t index;
    /**
     * The recipe or banner pattern selected.
     */
    HybridStr key;
    /**
     * Replaces the selection with another recipe or pattern of the menu's list.
     */
    const HybridTextOut *key_out;
};

/**
 * Since 1.5. `BEACON_EFFECT`.
 */
struct HybridBeaconEffectEvent {
    /**
     * Header; cancellable: nothing changes and the payment stays.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The beacon.
     */
    HybridBlockPos pos;
    /**
     * The primary effect (`key::NONE` for none); changeable.
     */
    HybridKey primary;
    /**
     * The secondary effect; changeable.
     */
    HybridKey secondary;
    /**
     * Whether the payment item is used up; changeable.
     */
    HybridBool consume;
};

/**
 * Since 1.5. `BUNDLE_SELECT`.
 */
struct HybridBundleSelectEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The slot of the open menu holding the bundle.
     */
    int32_t slot;
    /**
     * The bundle.
     */
    HybridItemStack bundle;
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
struct HybridAnvilDamageEvent {
    /**
     * Header; cancellable: the anvil stays as it is.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The anvil.
     */
    HybridBlockPos pos;
    /**
     * Its state.
     */
    HybridBlockState state;
    /**
     * The state it gets: 0 undamaged, 1 chipped, 2 damaged, 3 breaks; changeable.
     */
    int32_t damage;
};

/**
 * Since 1.5. `LECTERN_TAKE`, `LECTERN_INSERT` and `LECTERN_PAGE`.
 */
struct HybridLecternEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The lectern.
     */
    HybridBlockPos pos;
    /**
     * The book; changeable for `LECTERN_INSERT`.
     */
    HybridItemStack book;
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
struct HybridVehicleDamageEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The vehicle.
     */
    HybridUuid vehicle;
    /**
     * The entity responsible (`Uuid::NIL` for none).
     */
    HybridUuid attacker;
    /**
     * The damage type, e.g. `minecraft:player_attack`.
     */
    HybridKey damage_type;
    /**
     * The damage; changeable for `VEHICLE_DAMAGE`.
     */
    double damage;
};

/**
 * Since 1.5. `VEHICLE_MOVE`.
 */
struct HybridVehicleMoveEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The vehicle.
     */
    HybridUuid vehicle;
    /**
     * Where it was at the start of the tick.
     */
    HybridLocation from;
    /**
     * Where it is now.
     */
    HybridLocation to;
};

/**
 * Since 1.5. `VEHICLE_BLOCK_COLLISION`.
 */
struct HybridVehicleBlockEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The vehicle.
     */
    HybridUuid vehicle;
    /**
     * The block it ran into.
     */
    HybridBlockPos pos;
    /**
     * Its velocity before the collision, in blocks per tick.
     */
    HybridVec3 velocity;
};

/**
 * Since 1.5. `VEHICLE_ENTITY_COLLISION`.
 */
struct HybridVehicleCollisionEvent {
    /**
     * Header; cancellable: neither push nor pick-up.
     */
    HybridEventHeader header;
    /**
     * The vehicle.
     */
    HybridUuid vehicle;
    /**
     * The entity.
     */
    HybridUuid entity;
    /**
     * Bits of `vehicle_collision`.
     */
    uint32_t flags;
};

/**
 * `CHUNK_LOAD` and `CHUNK_UNLOAD`.
 */
struct HybridChunkEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
    HybridBool generated;
};

/**
 * `STRUCTURE_GENERATE`. Since 1.24.
 */
struct HybridStructureGenerateEvent {
    /**
     * Header; cancellable: the structure leaves this chunk out.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The structure, e.g. `minecraft:village_plains`.
     */
    HybridKey structure;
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
    HybridBlockBox bounds;
};

/**
 * `STRUCTURES_LOCATE`. Since 1.27.
 */
struct HybridStructuresLocateEvent {
    /**
     * Header; cancellable: the search finds nothing.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * Where the search starts.
     */
    HybridBlockPos origin;
    /**
     * The structures searched, e.g. `minecraft:stronghold`.
     */
    HybridItems_Key structures;
    /**
     * Replaces the structures searched: their names separated by spaces (plain text;
     * names of no structure of the world are left out).
     */
    const HybridTextOut *structures_out;
    /**
     * How far to search, in chunks (in placement spacings for spread structures);
     * changeable.
     */
    int32_t radius;
    /**
     * Whether only structures no exploration map leads to yet are found (the one
     * found is then marked as found); changeable.
     */
    HybridBool find_unexplored;
    /**
     * Whether `result` and `result_structure` are the result: a handler that sets it
     * ends the search with them, unless the event ends cancelled; changeable.
     */
    HybridBool found;
    /**
     * The result's position; changeable.
     */
    HybridBlockPos result;
    /**
     * The result's structure; changeable. A result without a known key is left out.
     */
    HybridKey result_structure;
};

/**
 * `CHUNKS_SAVED`. Since 1.12.
 */
struct HybridChunksSavedEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The chunks, each packed as `x & 0xffffffff | z << 32` (Vanilla's
     * `ChunkPos.toLong`). A capture (`chunks.capture`) taken in the handler reads
     * them at least as new as they were saved.
     */
    HybridItems_i64 chunks;
};

/**
 * `WORLD_SAVE`.
 */
struct HybridWorldEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
};

/**
 * `WEATHER_CHANGE`.
 */
struct HybridWeatherChangeEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
struct HybridTimeSkipEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
struct HybridPortalCreateEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The portal's lowest corner.
     */
    HybridBlockPos pos;
    /**
     * The entity whose travel created it (`Uuid::NIL` when fire lit it).
     */
    HybridUuid entity;
};

/**
 * `WORLD_LOAD` and `WORLD_UNLOAD`.
 */
struct HybridWorldLoadEvent {
    /**
     * Header; cancellable for unloading: it stays loaded.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * Its dimension key.
     */
    HybridStr dimension;
    /**
     * Its folder.
     */
    HybridStr folder;
    /**
     * Whether its chunks are saved (unloading).
     */
    HybridBool save;
};

/**
 * `WORLD_OVERLOAD`.
 */
struct HybridOverloadEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
    HybridStr sheds;
};

/**
 * `SPAWN_CHANGE`.
 */
struct HybridSpawnChangeEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The old spawn point.
     */
    HybridLocation from;
    /**
     * The new spawn point.
     */
    HybridLocation to;
};

/**
 * `DIFFICULTY_CHANGE`.
 */
struct HybridDifficultyEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
    HybridBool by_command;
    /**
     * Since 1.17. The player who ran the command (`Uuid::NIL` for the console and
     * others).
     */
    HybridUuid player;
};

/**
 * `GAME_RULE_CHANGE`.
 */
struct HybridGameRuleEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The player that changed it (`Uuid::NIL` for the console and others).
     */
    HybridUuid player;
    /**
     * The rule, e.g. `minecraft:keep_inventory`.
     */
    HybridStr rule;
    /**
     * The new value as text.
     */
    HybridStr value;
    /**
     * Replaces the value (plain text).
     */
    const HybridTextOut *value_out;
};

/**
 * `BORDER_SIZE_CHANGE`, `BORDER_SIZE_FINISH` and `BORDER_CENTER_CHANGE`.
 */
struct HybridBorderEvent {
    /**
     * Header; cancellable where the kind says so.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
struct HybridLightningEvent {
    /**
     * Header; cancellable.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The bolt (not in the world yet).
     */
    HybridUuid bolt;
    /**
     * Where it strikes.
     */
    HybridVec3 pos;
    /**
     * Whether it is only an effect (no fire, no damage).
     */
    HybridBool visual;
    /**
     * One of `lightning_cause`.
     */
    uint32_t cause;
};

/**
 * `RAID_TRIGGER`, `RAID_SPAWN_WAVE`, `RAID_FINISH` and `RAID_STOP`.
 */
struct HybridRaidEvent {
    /**
     * Header; cancellable for `RAID_TRIGGER`.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * The raid's id.
     */
    int32_t raid;
    /**
     * Its center.
     */
    HybridBlockPos center;
    /**
     * The player that triggered it (`RAID_TRIGGER`).
     */
    HybridUuid player;
    /**
     * The wave's leader (`RAID_SPAWN_WAVE`; `Uuid::NIL` for none).
     */
    HybridUuid leader;
    /**
     * The wave's raiders (`RAID_SPAWN_WAVE`) or the heroes (`RAID_FINISH`).
     */
    HybridItems_Uuid entities;
    /**
     * One of `raid_stop_reason` (`RAID_STOP`).
     */
    uint32_t reason;
};

/**
 * `BEDROCK_FORM_RESPONSE`.
 */
struct HybridFormResponseEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player (its Java UUID).
     */
    HybridUuid player;
    /**
     * The form's id from `bedrock.send_form`.
     */
    uint32_t form;
    /**
     * Whether the player closed the form without an answer (`data` is empty).
     */
    HybridBool closed;
    /**
     * The client's answer as JSON text, as the Bedrock form protocol defines it.
     */
    HybridStr data;
};

/**
 * `ENTITIES_LOAD` and `ENTITIES_UNLOAD`. Since 1.30.
 */
struct HybridChunkEntitiesEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
    HybridItems_Uuid entities;
};

/**
 * `VOICE_CONNECTED`, `VOICE_DISCONNECTED` and `VOICE_SPEAK`. Since 1.13.
 */
struct HybridVoiceEvent {
    /**
     * Header; cancellable for `VOICE_SPEAK` only.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * `VOICE_SPEAK`: whether the player whispers (the shorter whisper distance).
     */
    HybridBool whispering;
};

/**
 * `PLAYER_CLIENT_OPTIONS`. Since 1.3.
 */
struct HybridClientOptionsEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The language, e.g. `en_us`.
     */
    HybridStr locale;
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
    HybridBool chat_colors;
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
    HybridBool text_filtering;
    /**
     * Whether the player may be listed in the server list's player sample.
     */
    HybridBool server_listings;
    /**
     * The particle status, Vanilla's id: 0 all, 1 decreased, 2 minimal.
     */
    uint32_t particle_status;
};

/**
 * `PLAYER_CLIENT_LOADED`. Since 1.3.
 */
struct HybridClientLoadedEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Whether the server stopped waiting for the client (no `player_loaded` in time).
     */
    HybridBool timed_out;
};

/**
 * `PLAYER_INPUT`. Since 1.3.
 */
struct HybridInputEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The keys held now (`input_key` bits).
     */
    uint32_t keys;
};

/**
 * `PLAYER_ARM_SWING`. Since 1.3.
 */
struct HybridArmSwingEvent {
    /**
     * Header; cancellable: nobody sees the swing.
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The hand, one of `hand`.
     */
    uint32_t hand;
};

/**
 * `PLAYER_USE_UNKNOWN_ENTITY`. Since 1.3.
 */
struct HybridUnknownEntityEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The entity id the client sent (no entity of the server has it, e.g. one a
     * plugin only sent to the client).
     */
    int32_t entity_id;
    /**
     * Whether the player attacked it (else it interacted).
     */
    HybridBool attack;
    /**
     * The hand, one of `hand` (the main hand for an attack).
     */
    uint32_t hand;
    /**
     * Where the player clicked, relative to the entity's position; zero for an attack.
     */
    HybridVec3 point;
};

/**
 * `PLAYER_RECIPE_BOOK_SETTINGS`. Since 1.3.
 */
struct HybridRecipeBookSettingsEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * The book, Vanilla's id: 0 crafting, 1 furnace, 2 blast furnace, 3 smoker.
     */
    uint32_t book;
    /**
     * Whether the book is open.
     */
    HybridBool open;
    /**
     * Whether it shows only craftable recipes.
     */
    HybridBool filtering;
};

/**
 * `PLAYER_CONNECTION_CLOSE`. Since 1.3.
 */
struct HybridConnectionCloseEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * Its IP address.
     */
    HybridStr address;
};

/**
 * `PLAYER_SPAWN_LOCATION`. Since 1.3.
 */
struct HybridSpawnLocationEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * Whether the server has no saved data of the player (its first join).
     */
    HybridBool new_player;
    /**
     * Where the player appears: its saved place, else the world spawn (a new player
     * then lands around it); changeable (a new player lands exactly there).
     */
    HybridLocation location;
};

/**
 * `SERVER_COMMAND`. Since 1.3.
 */
struct HybridServerCommandEvent {
    /**
     * Header; cancellable: the command does not run.
     */
    HybridEventHeader header;
    /**
     * Who runs it, one of `command_sender`.
     */
    uint32_t sender;
    /**
     * The command line without `/`.
     */
    HybridStr command;
    /**
     * Replaces the command line that runs (plain).
     */
    const HybridTextOut *command_out;
    /**
     * Since 1.15. The address of the RCON client (`host:port`), empty for the console;
     * read it only when the header's size covers it.
     */
    HybridStr address;
};

/**
 * `UNKNOWN_COMMAND`. Since 1.3.
 */
struct HybridUnknownCommandEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The player who ran it; nil for the console.
     */
    HybridUuid player;
    /**
     * The command line without `/`.
     */
    HybridStr command;
    /**
     * The error message as a JSON text component.
     */
    HybridStr message;
    /**
     * Replaces the error message; an empty text sends none.
     */
    const HybridTextOut *message_out;
};

/**
 * Since 1.9. `SERVER_MAINTENANCE`, which never fires (no maintenance mode any more).
 */
struct HybridMaintenanceEvent {
    /**
     * Header; cancellable: the mode stays as it is.
     */
    HybridEventHeader header;
    /**
     * Whether maintenance mode turns on (off: false).
     */
    HybridBool on;
    /**
     * The reason (plain text; empty for none).
     */
    HybridStr reason;
};

/**
 * Since 1.9. `SERVER_RESTART_SCHEDULE` and `SERVER_RESTART_CANCEL`.
 */
struct HybridRestartEvent {
    /**
     * Header; cancellable for `SERVER_RESTART_SCHEDULE`: no restart is scheduled.
     */
    HybridEventHeader header;
    /**
     * Seconds until the restart (`SERVER_RESTART_CANCEL`: those that were left).
     */
    uint32_t seconds;
    /**
     * The reason (plain text; empty for none).
     */
    HybridStr reason;
};

/**
 * Since 1.9. `SERVER_BACKUP_START` and `SERVER_BACKUP_FINISH`.
 */
struct HybridBackupEvent {
    /**
     * Header; cancellable for `SERVER_BACKUP_START`: no backup is made.
     */
    HybridEventHeader header;
    /**
     * The archive (`SERVER_BACKUP_FINISH`); empty until then and when it failed.
     */
    HybridStr path;
    /**
     * Whether the archive was written (`SERVER_BACKUP_FINISH`).
     */
    HybridBool ok;
};

/**
 * Since 1.9. `WORLD_PREGEN_START` and `WORLD_PREGEN_FINISH`.
 */
struct HybridPregenEvent {
    /**
     * Header; cancellable for `WORLD_PREGEN_START`: nothing is generated.
     */
    HybridEventHeader header;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
    HybridBool finished;
};

/**
 * `SERVER_LIST_PING`. Since 1.30.
 */
struct HybridServerListPingEvent {
    /**
     * Header; cancellable: the client gets no answer (the server looks offline).
     */
    HybridEventHeader header;
    /**
     * The client's address.
     */
    HybridStr address;
    /**
     * The host name and port the client connected to.
     */
    HybridStr hostname;
    /**
     * The client's protocol version.
     */
    int32_t client_protocol;
    /**
     * The message of the day as a JSON text component.
     */
    HybridStr motd;
    /**
     * Replaces the message of the day.
     */
    const HybridTextOut *motd_out;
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
    HybridBool hide_players;
    /**
     * The players shown when hovering, as a JSON array of `{"name": ..., "id": ...}`.
     */
    HybridStr sample;
    /**
     * Replaces the players shown (the same form).
     */
    const HybridTextOut *sample_out;
    /**
     * The icon as a `data:image/png;base64,` URL; empty for none.
     */
    HybridStr favicon;
    /**
     * Replaces the icon (an empty text: none).
     */
    const HybridTextOut *favicon_out;
    /**
     * The version name shown.
     */
    HybridStr version;
    /**
     * Replaces the version name.
     */
    const HybridTextOut *version_out;
    /**
     * The protocol version the client compares with its own; changeable.
     */
    int32_t protocol;
};

/**
 * `TICK_START` and `TICK_END`. Since 1.30.
 */
struct HybridTickEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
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
struct HybridPluginStateEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * The plugin's id.
     */
    HybridStr plugin;
    /**
     * Its version.
     */
    HybridStr version;
};

/**
 * `RESOURCES_RELOADED`. Since 1.30.
 */
struct HybridReloadEvent {
    /**
     * Header (not cancellable).
     */
    HybridEventHeader header;
    /**
     * One of `reload_cause`.
     */
    uint32_t cause;
};

/**
 * `PAPER_COMMAND_REGISTERED`. Since 1.35.
 */
struct HybridCommandRegisteredEvent {
    /**
     * Header; cancellable: the command is omitted from the player's command tree.
     */
    HybridEventHeader header;
    /**
     * The command name.
     */
    HybridStr command;
    /**
     * The registered command label.
     */
    HybridStr label;
    /**
     * The command's aliases.
     */
    HybridItems_Str aliases;
    /**
     * The Brigadier root literal name or node payload.
     */
    HybridStr literal;
    /**
     * Replaces the Brigadier root literal or node JSON payload.
     */
    const HybridTextOut *literal_out;
    /**
     * Serialized Brigadier node and argument descriptor JSON.
     */
    HybridStr brigadier_json;
    /**
     * Non-zero when raw arguments are used.
     */
    HybridBool raw_args;
};

/**
 * One node of a command tree.
 */
struct HybridCommandNode {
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
    HybridStr name;
    /**
     * One of `arg` (arguments only).
     */
    uint32_t arg_type;
    /**
     * Non-zero when `min` applies.
     */
    HybridBool has_min;
    /**
     * Lower bound of numeric arguments.
     */
    double min;
    /**
     * Non-zero when `max` applies.
     */
    HybridBool has_max;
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
    HybridStr permission;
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
struct HybridCommandSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The nodes.
     */
    HybridItems_CommandNode nodes;
    /**
     * Runs the commands of this tree.
     */
    HybridCommandFn execute;
    /**
     * Answers the suggestion providers of this tree.
     */
    HybridSuggestFn suggest;
    /**
     * Passed to `execute` and `suggest`; never freed (commands live as long as the
     * server).
     */
    void *user;
    /**
     * Since 1.4. Bits of `command_flag` (a smaller record has none).
     */
    uint32_t flags;
};

/**
 * Who runs a command.
 */
struct HybridSender {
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
    HybridUuid entity;
    /**
     * The sender's world, `WorldHandle::NONE` for the console.
     */
    HybridWorldHandle world;
    /**
     * The sender's position.
     */
    HybridVec3 pos;
};

/**
 * A parsed command argument. In an array the arguments are `size` bytes apart.
 */
struct HybridCommandArg {
    /**
     * Size of this record in bytes (the same for all arguments of an array).
     */
    uint32_t size;
    /**
     * The argument's name.
     */
    HybridStr name;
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
    HybridStr text;
    /**
     * Block positions.
     */
    HybridBlockPos pos;
    /**
     * Positions and rotations (`VEC3`, `ROTATION`).
     */
    HybridVec3 vec;
    /**
     * Players and entities selected (`PLAYER`, `PLAYERS`, `ENTITY`, `ENTITIES`).
     */
    HybridItems_Uuid entities;
};

/**
 * A command to run.
 */
struct HybridCommandInvocation {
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
    const HybridSender *sender;
    /**
     * The whole command line without `/`.
     */
    HybridStr line;
    /**
     * The arguments, `size` bytes apart.
     */
    HybridItems_CommandArg args;
};

/**
 * What a command `Commands::run` ran ended with.
 */
struct HybridCommandResult {
    /**
     * Non-zero when the line's first word names a command the sender may use.
     */
    HybridBool known;
    /**
     * Non-zero when the whole line parsed (else it did not run; the sender got the
     * error).
     */
    HybridBool parsed;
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
struct HybridServerCommand {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name, e.g. `teleport`, `tp` or `minecraft:version`.
     */
    HybridStr name;
    /**
     * The permission node a permission provider decides it by, e.g.
     * `minecraft.command.teleport` (also for its alias `tp`); empty for none.
     */
    HybridStr permission;
    /**
     * The permission level needed when no provider decides (0 = everyone .. 4 = owners).
     */
    uint32_t level;
    /**
     * Non-zero for an alias that redirects to another command.
     */
    HybridBool alias;
};

/**
 * A request for suggestions of a custom provider.
 */
struct HybridSuggestRequest {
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
    const HybridSender *sender;
    /**
     * The text of the argument typed so far.
     */
    HybridStr remaining;
    /**
     * The arguments parsed before this one, `size` bytes apart.
     */
    HybridItems_CommandArg args;
    /**
     * Since 1.6. Non-zero when the sender's position includes a rotation.
     */
    HybridBool has_rotation;
    /**
     * Since 1.6. Yaw of the command source in degrees.
     */
    float yaw;
    /**
     * Since 1.6. Pitch of the command source in degrees.
     */
    float pitch;
};

/**
 * A chat message of a chat type (`Players::send_chat`). Since 1.16.
 */
struct HybridChatSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The chat type, e.g. `minecraft:chat`, `minecraft:say_command` or a data
     * pack's.
     */
    HybridStr chat_type;
    /**
     * The message.
     */
    HybridText message;
    /**
     * The sender's name as the type shows it.
     */
    HybridText sender;
    /**
     * The target's name for types that show one (`minecraft:msg_command_incoming`);
     * an empty text for none.
     */
    HybridText target;
};

/**
 * A title for `send_title`.
 */
struct HybridTitleSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The title; empty for none.
     */
    HybridText title;
    /**
     * The subtitle; empty for none.
     */
    HybridText subtitle;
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
struct HybridSoundSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The sound event, e.g. `minecraft:entity.experience_orb.pickup` (also sounds of
     * resource packs).
     */
    HybridStr sound;
    /**
     * One of `sound_source`.
     */
    uint32_t source;
    /**
     * Where it plays.
     */
    HybridVec3 pos;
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
struct HybridParticleSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The particle as `/particle` takes it: its id with options as SNBT, e.g.
     * `minecraft:dust{color:[1.0,0.0,0.0],scale:1.0}`.
     */
    HybridStr particle;
    /**
     * Where they appear.
     */
    HybridVec3 pos;
    /**
     * The spread on each axis (with `count` 0: the direction of motion).
     */
    HybridVec3 delta;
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
    HybridBool force;
};

/**
 * What the server knows about an online player (`info`).
 */
struct HybridPlayerInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its world.
     */
    HybridWorldHandle world;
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
struct HybridClientInfo {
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
    HybridStr version;
    /**
     * The brand it sent (`minecraft:brand`, e.g. `vanilla`); empty when it sent none.
     */
    HybridStr brand;
    /**
     * Its address (`ip:port`, an IPv6 address in brackets; behind a forwarding proxy
     * the forwarded one).
     */
    HybridStr address;
    /**
     * Since 1.8. The host and port the client connected to as its handshake named
     * them (`host:port`, Paper's `getVirtualHost`), empty when unknown; present when
     * `size` covers it.
     */
    HybridStr virtual_host;
};

/**
 * A player's movement state as the server holds it (`state`). Fields marked
 * "detailed" are only filled with `player_flag::DETAILED`.
 */
struct HybridPlayerState {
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
    HybridVec3 pos;
    /**
     * The bounding box at `pos` in its current pose.
     */
    HybridAabb bounds;
    /**
     * Motion in blocks per tick (`getDeltaMovement`).
     */
    HybridVec3 velocity;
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
struct HybridBlockChange {
    /**
     * Where.
     */
    HybridBlockPos pos;
    /**
     * The state it shows.
     */
    HybridBlockState state;
};

/**
 * Since 1.4. A sign one player sees (`send_sign`).
 */
struct HybridSignSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The lines of the front, up to four (missing ones are empty).
     */
    HybridItems_Text front;
    /**
     * The lines of the back, up to four.
     */
    HybridItems_Text back;
    /**
     * The dye colour of the text of both sides, e.g. `red`; empty for `black`.
     */
    HybridStr color;
    /**
     * `sign_flag` bits.
     */
    uint32_t flags;
};

/**
 * Since 1.4. An equipment slot as one player sees it (`send_equipment`).
 */
struct HybridEquipmentItem {
    /**
     * One of `equipment_slot`.
     */
    uint32_t slot;
    /**
     * The stack it shows (the host copies it).
     */
    HybridItemStack stack;
};

/**
 * Since 1.4. A resource pack the client loads (`push_resource_pack`).
 */
struct HybridResourcePackSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The pack's id: a pack with the same id replaces it.
     */
    HybridUuid id;
    /**
     * Where the client downloads it.
     */
    HybridStr url;
    /**
     * Its SHA-1 as 40 hexadecimal digits; empty for none.
     */
    HybridStr hash;
    /**
     * The text of the prompt; empty for the client's own.
     */
    HybridText prompt;
    /**
     * Non-zero when the player must accept it (declining disconnects).
     */
    HybridBool required;
};

/**
 * Since 1.5. When a player played (`play_times`), in milliseconds since the Unix
 * epoch, 0 for unknown; kept in its saved data as Bukkit servers keep them.
 */
struct HybridPlayTimes {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Non-zero when the server had saved data of the player before its current (for an
     * offline player: last) join (`hasPlayedBefore`).
     */
    HybridBool played_before;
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
struct HybridPlayerPosition {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Its world.
     */
    HybridWorldHandle world;
    /**
     * Its position (feet).
     */
    HybridVec3 pos;
    /**
     * Its eye position.
     */
    HybridVec3 eye;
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
 * Since 1.15. A player the server has data of (`known`).
 */
struct HybridKnownPlayer {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Its name as the server's user cache, operator, whitelist or ban lists know it;
     * empty when none does.
     */
    HybridStr name;
};

/**
 * Since 1.20. Non-blocking per-tick snapshot of an online player (`snapshot`,
 * `snapshots`), readable from any thread without waiting for its world.
 */
struct HybridPlayerSnapshot {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Bits of `snapshot_flag`.
     */
    uint32_t flags;
    /**
     * The player.
     */
    HybridUuid player;
    /**
     * Its world (`WorldHandle::NONE` before it enters a world).
     */
    HybridWorldHandle world;
    /**
     * Entity network id (`prop::NETWORK_ID`).
     */
    int32_t entity_id;
    /**
     * Game mode (`game_mode`).
     */
    uint32_t game_mode;
    /**
     * Operator level (0 for none).
     */
    uint32_t op_level;
    /**
     * Ping in milliseconds.
     */
    int32_t ping;
    /**
     * Client view distance in chunks (2..=32).
     */
    int32_t client_view_distance;
    /**
     * Position of the feet.
     */
    HybridVec3 pos;
    /**
     * Eye position.
     */
    HybridVec3 eye;
    /**
     * Yaw in degrees.
     */
    float yaw;
    /**
     * Pitch in degrees.
     */
    float pitch;
    /**
     * Current health.
     */
    float health;
    /**
     * Maximum health.
     */
    float max_health;
    /**
     * Absorption hearts.
     */
    float absorption;
    /**
     * Food level (0..=20).
     */
    int32_t food;
    /**
     * Food saturation.
     */
    float saturation;
    /**
     * Food exhaustion.
     */
    float exhaustion;
    /**
     * Experience level.
     */
    int32_t xp_level;
    /**
     * Experience progress to the next level (0..=1).
     */
    float xp_progress;
    /**
     * Total experience points.
     */
    int32_t xp_total;
    /**
     * Walking speed (`prop::PLAYER_WALK_SPEED`).
     */
    float walk_speed;
    /**
     * Flying speed (`prop::PLAYER_FLY_SPEED`).
     */
    float fly_speed;
    /**
     * Selected hotbar slot (0..=8).
     */
    int32_t held_slot;
};

/**
 * A team of the main scoreboard (`team`): its options as `/team modify` takes them.
 */
struct HybridTeamInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * The display name as JSON text.
     */
    HybridStr display_name;
    /**
     * The prefix as JSON text.
     */
    HybridStr prefix;
    /**
     * The suffix as JSON text.
     */
    HybridStr suffix;
    /**
     * The colour name, or `reset`.
     */
    HybridStr color;
    /**
     * Friendly fire.
     */
    HybridBool friendly_fire;
    /**
     * Members see invisible members.
     */
    HybridBool see_friendly_invisibles;
    /**
     * `nametagVisibility`.
     */
    HybridStr nametag_visibility;
    /**
     * `deathMessageVisibility`.
     */
    HybridStr death_message_visibility;
    /**
     * `collisionRule`.
     */
    HybridStr collision_rule;
    /**
     * The members in join order (names, or entity UUIDs as text).
     */
    HybridItems_Str members;
};

/**
 * An objective of the main scoreboard (`objectives`). Since 1.1.
 */
struct HybridObjectiveInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * Its criterion, e.g. `dummy`.
     */
    HybridStr criterion;
    /**
     * The display name as JSON text.
     */
    HybridStr display;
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
    HybridStr format_value;
    /**
     * The display slots (`display_slot`) that show it.
     */
    HybridItems_u32 slots;
};

/**
 * A score of an objective (`scores`). Since 1.1.
 */
struct HybridScoreInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The holder.
     */
    HybridStr holder;
    /**
     * The value.
     */
    int32_t value;
    /**
     * Locked (`trigger` objectives).
     */
    HybridBool locked;
    /**
     * The display name override as JSON text; empty for none.
     */
    HybridStr display;
    /**
     * One of `number_format`.
     */
    uint32_t number_format;
    /**
     * The number format's value as JSON text; empty for none.
     */
    HybridStr format_value;
};

/**
 * A boss bar's state (`get`, `set`).
 */
struct HybridBossBarState {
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
    HybridBool visible;
};

/**
 * A boss bar with its name and players (`info`).
 */
struct HybridBossBarInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its key.
     */
    HybridStr key;
    /**
     * Its name as JSON text.
     */
    HybridStr name;
    /**
     * Its state.
     */
    HybridBossBarState state;
    /**
     * The players it is shown to.
     */
    HybridItems_Uuid players;
};

/**
 * The boss bar of an entity (`entity_bar`, `set_entity_bar`). Since 1.1.
 */
struct HybridEntityBarState {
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
    HybridBool visible;
};

/**
 * The boss bar of an entity with its name and players (`entity_bar`). Since 1.1.
 */
struct HybridEntityBarInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name as JSON text.
     */
    HybridStr name;
    /**
     * Its state.
     */
    HybridEntityBarState state;
    /**
     * The players it is shown to.
     */
    HybridItems_Uuid players;
};

/**
 * What `stats` reports.
 */
struct HybridServerStats {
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
 * An entry of an access list (`access_set`).
 */
struct HybridAccessEntry {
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
    HybridUuid player;
    /**
     * The player's name, or the IP address for `IP_BAN`.
     */
    HybridStr name;
    /**
     * The reason of a ban; empty for none.
     */
    HybridStr reason;
};

/**
 * Where `damage` comes from (Vanilla's `DamageSource`). Since 1.3.
 */
struct HybridDamageSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The damage type (`minecraft:damage_type`); `key::NONE`: `minecraft:generic`.
     */
    HybridKey kind;
    /**
     * The responsible entity (`causingEntity`), nil for none.
     */
    HybridUuid causing;
    /**
     * The entity that hit (`directEntity`), nil for none.
     */
    HybridUuid direct;
    /**
     * Whether `pos` is set.
     */
    uint32_t has_pos;
    /**
     * Where it came from (`sourcePosition`), else the direct entity's position.
     */
    HybridVec3 pos;
};

/**
 * An entity to spawn (`spawn`).
 */
struct HybridSpawnSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its type, e.g. the key of `minecraft:zombie`.
     */
    HybridKey kind;
    /**
     * Where.
     */
    HybridVec3 pos;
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
    HybridStr nbt;
};

/**
 * An entity as `in_box` reports it.
 */
struct HybridEntityInfo {
    /**
     * Its UUID.
     */
    HybridUuid uuid;
    /**
     * Its position.
     */
    HybridVec3 pos;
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
    HybridKey kind;
};

/**
 * An attribute's base and its value with modifiers.
 */
struct HybridAttributeValue {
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
struct HybridAttributeModifier {
    /**
     * Its id (`namespace:path`; without a namespace the plugin's id).
     */
    HybridStr id;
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
struct HybridEffectSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The effect, e.g. the key of `minecraft:speed`.
     */
    HybridKey effect;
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
struct HybridActionSpec {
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
    HybridUuid target;
    /**
     * The block the action is aimed at.
     */
    HybridBlockPos pos;
    /**
     * Since 1.11. Text the action takes (SNBT), empty otherwise; read only when
     * `size` covers it.
     */
    HybridStr data;
};

/**
 * What a plugin goal sees of its mob.
 */
struct HybridGoalMob {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The mob.
     */
    HybridUuid mob;
    /**
     * The world.
     */
    HybridWorldHandle world;
    /**
     * Its position.
     */
    HybridVec3 pos;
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
    HybridBool on_ground;
    /**
     * Its navigation follows a path.
     */
    HybridBool navigating;
    /**
     * Its target (`Uuid::NIL` for none).
     */
    HybridUuid target;
    /**
     * The target's position.
     */
    HybridVec3 target_pos;
    /**
     * The world's game time.
     */
    int64_t game_time;
};

/**
 * What a plugin goal's tick makes its mob do.
 */
struct HybridGoalAction {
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
    HybridVec3 move_to;
    /**
     * Speed modifier of the walk (1 is the mob's normal speed).
     */
    double speed;
    /**
     * Where to look (`LOOK`).
     */
    HybridVec3 look_at;
    /**
     * The new target (`TARGET`).
     */
    HybridUuid target;
};

/**
 * A goal a plugin adds to one mob (`add_goal`). Its functions run on the mob's owner
 * during its AI tick, without a context.
 */
struct HybridGoalSpec {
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
    HybridBool target;
    /**
     * Whether it should start.
     */
    HybridGoalCheckFn can_use;
    /**
     * Whether it should go on (none: `can_use`).
     */
    HybridGoalCheckFn can_continue;
    /**
     * Called when it starts.
     */
    HybridGoalFn start;
    /**
     * Called when it stops.
     */
    HybridGoalFn stop;
    /**
     * Called every tick while it runs.
     */
    HybridGoalTickFn tick;
    /**
     * Frees `user` when the goal or the mob is gone.
     */
    HybridDropFn drop;
    /**
     * Passed to the functions.
     */
    void *user;
};

/**
 * An NPC to spawn (`spawn_npc`): an entity a plugin controls, which is never saved and
 * never despawns.
 */
struct HybridNpcSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The entity type: `minecraft:player` for a player NPC (clients see a player with
     * the profile below; the server keeps a mannequin), else a living entity's type.
     */
    HybridKey kind;
    /**
     * Where it spawns.
     */
    HybridVec3 pos;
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
    HybridUuid uuid;
    /**
     * A player NPC's profile name (1 to 16 characters).
     */
    HybridStr name;
    /**
     * A player NPC's profile properties as a JSON array of `{"name", "value",
     * "signature"}` (`textures` carries the skin); empty for none.
     */
    HybridStr properties;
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
struct HybridContextGoalSpec {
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
    HybridBool target;
    /**
     * The goal's key (Paper's `GoalKey`), listed by `goals`.
     */
    HybridKey key;
    /**
     * Whether it should start.
     */
    HybridContextGoalCheckFn can_use;
    /**
     * Whether it should go on (none: `can_use`).
     */
    HybridContextGoalCheckFn can_continue;
    /**
     * Called when it starts.
     */
    HybridContextGoalFn start;
    /**
     * Called when it stops.
     */
    HybridContextGoalFn stop;
    /**
     * Called every tick while it runs; what it writes to `action` happens after it.
     */
    HybridContextGoalTickFn tick;
    /**
     * Frees `user` when the goal or the mob is gone.
     */
    HybridDropFn drop;
    /**
     * Passed to the functions.
     */
    void *user;
};

/**
 * Since 1.1. A goal of a mob (`goals`).
 */
struct HybridGoalInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its key: a Vanilla goal's class name in snake case without `Goal`
     * (`minecraft:melee_attack`), a plugin goal's own key or `hybrid:plugin` for one
     * without.
     */
    HybridKey key;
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
    HybridBool running;
    /**
     * It belongs to the target selector.
     */
    HybridBool target;
};

/**
 * Since 1.1. A point of a path (`find_path`, `path`).
 */
struct HybridPathPoint {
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
    HybridBlockPos pos;
};

/**
 * A new extra world for `create`.
 */
struct HybridWorldCreate {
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
    HybridStr name;
    /**
     * One of `environment` (not `CUSTOM`).
     */
    uint32_t environment;
    /**
     * `normal`, `flat`, `void`, `amplified`, `large_biomes`, the key of a dimension
     * whose generator it takes, or a named plugin generator (`plugin:<name>[:<id>]`);
     * empty for `normal`.
     */
    HybridStr generator;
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
    HybridStr dimension_type;
    /**
     * Since 1.9. The spawn of a new world with `world_create_flag::SPAWN` (its block
     * is the one that contains it).
     */
    HybridVec3 spawn;
    /**
     * Since 1.9. The spawn's yaw in degrees with `world_create_flag::SPAWN`.
     */
    float spawn_yaw;
};

/**
 * What `info` tells about a world.
 */
struct HybridWorldInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The world.
     */
    HybridWorldHandle world;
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
    HybridStr dimension;
    /**
     * Its folder name (the default world's `level-name` for its dimensions).
     */
    HybridStr folder;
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
    HybridStr dimension_type;
    /**
     * Since 1.16. The folder of its chunks (`region/`, `entities/`, `poi/`, `data/`),
     * relative to the server folder: `world/dimensions/minecraft/overworld` for the
     * default world's overworld (Paper's `World.getWorldPath`). Empty before the world
     * was first loaded.
     */
    HybridStr dimension_dir;
};

/**
 * A world's weather as `level.dat` keeps it: times in ticks, 0 when not set (Vanilla
 * then rolls a new one).
 */
struct HybridWeatherInfo {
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
    HybridBool raining;
    /**
     * Since 1.12. The thunder flag (`isThundering`), kept also while it does not rain
     * (`weather` is then `weather::CLEAR`).
     */
    HybridBool thundering;
};

/**
 * A world border, as `/worldborder` shows it.
 */
struct HybridBorderInfo {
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
struct HybridExplosionSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its centre.
     */
    HybridVec3 center;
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
    HybridUuid source;
};

/**
 * A ray (`raytrace`).
 */
struct HybridRaySpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it starts.
     */
    HybridVec3 from;
    /**
     * Where it ends.
     */
    HybridVec3 to;
    /**
     * Bits of `raytrace_flag`.
     */
    uint32_t flags;
    /**
     * An entity it passes through, `Uuid::NIL` for none.
     */
    HybridUuid ignore;
};

/**
 * What a ray hit.
 */
struct HybridRayHit {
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
    HybridVec3 pos;
    /**
     * The block hit (`BLOCK`).
     */
    HybridBlockPos block;
    /**
     * The face hit (`BLOCK`), one of `face`.
     */
    uint32_t face;
    /**
     * The entity hit (`ENTITY`).
     */
    HybridUuid entity;
};

/**
 * A configured feature to place (`place_feature`).
 */
struct HybridFeatureSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The configured feature's key (`minecraft:worldgen/feature`), e.g.
     * `minecraft:fancy_oak`.
     */
    HybridStr feature;
    /**
     * Where it grows from, as a sapling's position.
     */
    HybridBlockPos origin;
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
struct HybridFeatureBlock {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where.
     */
    HybridBlockPos pos;
    /**
     * Its numeric block state after the feature.
     */
    HybridBlockState state;
};

/**
 * Since 1.5. A structure `locate_structure` found.
 */
struct HybridStructureHit {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it is (`/locate`'s position: the start chunk's, at y 64 for most).
     */
    HybridBlockPos pos;
    /**
     * The structure (`minecraft:worldgen/structure`).
     */
    HybridKey structure;
};

/**
 * Since 1.5. The state of a world's dragon fight (`dragon_fight`).
 */
struct HybridDragonFightInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The fight's dragon, `Uuid::NIL` when there is none.
     */
    HybridUuid dragon;
    /**
     * Where the exit portal is (valid with `has_portal`).
     */
    HybridBlockPos portal;
    /**
     * Whether the fight knows its exit portal.
     */
    HybridBool has_portal;
    /**
     * Whether the dragon was killed before (`previouslyKilled`).
     */
    HybridBool previously_killed;
    /**
     * Whether the dragon is dead now (`dragonKilled`).
     */
    HybridBool dragon_killed;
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
struct HybridMoveQuery {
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
    HybridAabb bounds;
    /**
     * The movement in blocks, at most `query_limits::MAX_EXTENT` along each axis.
     */
    HybridVec3 movement;
    /**
     * How high the box steps up onto blocks (0.6 for players), 0 for no step.
     */
    float step_height;
};

/**
 * What `collide_move` answers.
 */
struct HybridMoveResult {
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
    HybridVec3 movement;
};

/**
 * Since 1.6. A biome search (`locate_biome`).
 */
struct HybridBiomeSearch {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where the search starts.
     */
    HybridBlockPos from;
    /**
     * The biomes to find: ids or `#tag`s (`minecraft:worldgen/biome`), separated by
     * spaces.
     */
    HybridStr biomes;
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
struct HybridBiomeHit {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it is (the sampled position).
     */
    HybridBlockPos pos;
    /**
     * The biome (`minecraft:worldgen/biome`).
     */
    HybridKey biome;
};

/**
 * Since 1.10. A point of interest `poi` found.
 */
struct HybridPoiHit {
    /**
     * Its block.
     */
    HybridBlockPos pos;
    /**
     * Its type (`minecraft:point_of_interest_type`).
     */
    HybridKey kind;
};

/**
 * Since 1.10. A world clock of a world (`clock`, `set_clock`).
 */
struct HybridClockInfo {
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
    HybridBool paused;
};

/**
 * Since 1.17. Which players of a world see particles or hear a sound (`particles`,
 * `play_sound`).
 */
struct HybridBroadcast {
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
    HybridUuid except;
};

/**
 * The light at a position.
 */
struct HybridLight {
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
struct HybridBlockActionSpec {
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
    HybridUuid target;
    /**
     * A second position the action takes.
     */
    HybridBlockPos at;
    /**
     * Text the action takes, empty otherwise.
     */
    HybridStr data;
};

/**
 * Since 1.12. A single block and optional block entity change.
 */
struct HybridBlockUpdate {
    /**
     * Record size in bytes.
     */
    uint32_t size;
    /**
     * Target state.
     */
    HybridBlockState state;
    /**
     * One of `set_mode`. Replacement always suppresses container drops.
     */
    uint32_t mode;
    /**
     * Allow changing the block type.
     */
    HybridBool force;
    /**
     * Required live block entity identity, or zero for an unbound snapshot.
     */
    uint32_t identity;
    /**
     * Top-level replacements as a binary named compound, or empty.
     */
    HybridBytes nbt;
    /**
     * Top-level fields to remove.
     */
    HybridItems_Str remove;
};

/**
 * Since 1.9. A world's read key (`Blocks::read_key`): opaque, compared only for
 * equality of both fields.
 */
struct HybridReadKey {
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
struct HybridBellState {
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
 * indices, and the 64 biomes.
 */
struct HybridChunkSection {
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
    HybridItemsMut_BlockState palette;
    /**
     * Entries of `palette` written by a read.
     */
    uint32_t palette_len;
    /**
     * 4096 indices into `palette`, at `(y * 16 + z) * 16 + x` in section coordinates.
     * Empty in a write that changes only biomes; reads always need it.
     */
    HybridItemsMut_u16 indices;
    /**
     * 64 numeric biome ids (the order of `data.registry_entries` for
     * `minecraft:worldgen/biome`) at `(y * 4 + z) * 4 + x` in quart coordinates; empty
     * to skip them. In writes an entry of `u32::MAX` keeps the biome that is there.
     */
    HybridItemsMut_u32 biomes;
};

/**
 * A batch of whole sections of one chunk for `read` and `write`.
 */
struct HybridChunkData {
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
    HybridItemsMut_ChunkSection sections;
    /**
     * Reads: receives the chunk's block entities as `/data get block` shows them (with
     * `x`, `y`, `z` and `id`) as binary NBT: an uncompressed compound with an empty name
     * holding the list `block_entities`; null to skip them.
     */
    const HybridByteSink *block_entities_out;
    /**
     * Writes: block entity data in the same binary form, compounds with absolute `x`,
     * `y`, `z`, merged after the blocks are written as `/data merge block`; empty for
     * none.
     */
    HybridBytes block_entities_in;
    /**
     * Writes: set to the number of blocks that changed.
     */
    uint32_t changed;
};

/**
 * What runs when a chunk `request` ended.
 */
struct HybridChunkRequestSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Runs once on the owner of the chunk when the request ended, while the chunk is
     * held loaded: `state` tells whether it is loaded (not when it was never generated
     * and the request did not generate it, or it could not be read).
     */
    HybridTaskFn run;
    /**
     * Frees `user` after `run`, or when the request is dropped with its plugin.
     */
    HybridDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * Since 1.3. A structure that reaches into a chunk (`structures`).
 */
struct HybridStructureRef {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The structure (`minecraft:worldgen/structure`).
     */
    HybridKey structure;
    /**
     * The lowest corner of the box around its pieces.
     */
    HybridBlockPos min;
    /**
     * The highest corner of the box around its pieces (inclusive).
     */
    HybridBlockPos max;
};

/**
 * Since 1.6. What holds slots (`holder_size`, `slots`, `set_slots`, `offers`,
 * `set_offers`): only the fields its `kind` names count.
 */
struct HybridHolder {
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
    HybridUuid entity;
    /**
     * The block (`BLOCK`, `BLOCK_ENTITY`).
     */
    HybridBlockPos pos;
    /**
     * The block's world (`BLOCK`, `BLOCK_ENTITY`).
     */
    HybridWorldHandle world;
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
struct HybridMerchantOffer {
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
    HybridItemStack buy;
    /**
     * The second price, `item_stack::EMPTY` for none.
     */
    HybridItemStack buy_b;
    /**
     * What it sells.
     */
    HybridItemStack sell;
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
    HybridBool reward_exp;
};

/**
 * A stack in a slot of a menu.
 */
struct HybridSlotItem {
    /**
     * The slot.
     */
    uint32_t slot;
    /**
     * The stack (the host copies it).
     */
    HybridItemStack stack;
};

/**
 * A menu a plugin opens for a player (`open_menu`).
 */
struct HybridMenuSpec {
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
    HybridStr menu_type;
    /**
     * The title.
     */
    HybridText title;
    /**
     * The items (ignored with a `container`).
     */
    HybridItems_SlotItem items;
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
    HybridBool bound;
    /**
     * Since 1.3. The workstation's position with `bound`.
     */
    HybridBlockPos block;
    /**
     * Since 1.3. With `menu_type` `minecraft:merchant`: a plugin's merchant (Bukkit's
     * `Server.createMerchant`) trading these offers, an SNBT list of Vanilla's
     * `MerchantOffer` compounds (`[{buy:{id:"minecraft:emerald",count:3},sell:{...},
     * maxUses:12,uses:0}, ...]`). Trades work as Vanilla's and count the offers' uses;
     * no levels or experience as a villager has (`menu_offers` reads them back).
     */
    HybridStr offers;
};

/**
 * Since 1.3. The player's open merchant menu (`merchant`).
 */
struct HybridMerchantMenuInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The villager or wandering trader it trades with, `Uuid::NIL` for a plugin's
     * merchant.
     */
    HybridUuid entity;
    /**
     * The offer the player picked (`selectionHint`), -1 for none.
     */
    int32_t selected;
};

/**
 * Since 1.2. The anvil fields of a player's open anvil menu beyond its data slot.
 */
struct HybridAnvilState {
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
    HybridBool bypass_enchantment_level_restriction;
};

/**
 * One binding, captured when a view is built.
 */
struct HybridMenuTarget {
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
    HybridWorldHandle world;
    /**
     * The player or merchant that owns the contents.
     */
    HybridUuid entity;
    /**
     * Block position or first half.
     */
    HybridBlockPos pos;
    /**
     * Second half of a double chest.
     */
    HybridBlockPos other;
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
    HybridBool reachable;
    /**
     * A nonzero session identifier chosen by the caller.
     */
    uint64_t session;
};

/**
 * One item or item tag an ingredient accepts.
 */
struct HybridRecipeChoice {
    /**
     * One of `choice_kind`.
     */
    uint32_t kind;
    /**
     * The item or tag id; the stack's SNBT for `choice_kind::STACK`.
     */
    HybridStr key;
};

/**
 * An ingredient: any of its choices (one tag, or items).
 */
struct HybridRecipeIngredient {
    /**
     * The choices.
     */
    HybridItems_RecipeChoice choices;
};

/**
 * A symbol of a shaped recipe's pattern with its ingredient.
 */
struct HybridPatternKey {
    /**
     * The symbol, a Unicode code point.
     */
    uint32_t symbol;
    /**
     * The ingredient.
     */
    HybridRecipeIngredient ingredient;
};

/**
 * A recipe (`add`, `info`). The fields a type does not use are empty or zero.
 */
struct HybridRecipe {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id, `namespace:path`; a plugin's recipes have its id as namespace.
     */
    HybridStr key;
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
    HybridStr group;
    /**
     * The result (the host copies it).
     */
    HybridItemStack result;
    /**
     * The rows of a shaped recipe, at most 3 of at most 3 symbols (space: empty).
     */
    HybridItems_Str pattern;
    /**
     * The symbols of a shaped recipe's pattern.
     */
    HybridItems_PatternKey keys;
    /**
     * The ingredients of the other types, in the order `recipe_type` gives.
     */
    HybridItems_RecipeIngredient ingredients;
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
    HybridBool show_notification;
    /**
     * The trim pattern of a smithing trim recipe, e.g. `minecraft:coast`.
     */
    HybridStr trim_pattern;
};

/**
 * A toast to show (`Advancements::toast`). Since 1.2.
 */
struct HybridToastSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The icon (the host copies the stack).
     */
    HybridItemStack icon;
    /**
     * The title.
     */
    HybridText title;
    /**
     * One of `advancement_frame`: the toast's frame and its header (advancement
     * made, goal reached, challenge complete).
     */
    uint32_t frame;
};

/**
 * How an advancement shows in the advancement screen.
 */
struct HybridAdvancementDisplay {
    /**
     * The title as JSON text.
     */
    HybridStr title;
    /**
     * The description as JSON text.
     */
    HybridStr description;
    /**
     * The icon (a new handle the caller releases).
     */
    HybridItemStack icon;
    /**
     * The background texture of a root; empty for none.
     */
    HybridStr background;
    /**
     * One of `advancement_frame`.
     */
    uint32_t frame;
    /**
     * A toast when it is completed.
     */
    HybridBool show_toast;
    /**
     * A chat message when it is completed.
     */
    HybridBool announce_to_chat;
    /**
     * Hidden until it is completed.
     */
    HybridBool hidden;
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
struct HybridAdvancementRequirement {
    /**
     * The criteria names.
     */
    HybridItems_Str criteria;
};

/**
 * An advancement (`info`).
 */
struct HybridAdvancementInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id.
     */
    HybridStr key;
    /**
     * Its parent's id; empty for a root.
     */
    HybridStr parent;
    /**
     * The id of the root of its tree.
     */
    HybridStr root;
    /**
     * Its children's ids.
     */
    HybridItems_Str children;
    /**
     * Its criteria names.
     */
    HybridItems_Str criteria;
    /**
     * All lists must be completed.
     */
    HybridItems_AdvancementRequirement requirements;
    /**
     * Its name as JSON text (the decorated title, or the id).
     */
    HybridStr name;
    /**
     * It shows in the advancement screen; `display` is filled.
     */
    HybridBool has_display;
    /**
     * How it shows.
     */
    HybridAdvancementDisplay display;
    /**
     * Experience its rewards give.
     */
    int32_t reward_experience;
};

/**
 * A criterion of a player's progress.
 */
struct HybridCriterionProgress {
    /**
     * Its name.
     */
    HybridStr criterion;
    /**
     * It is obtained.
     */
    HybridBool done;
    /**
     * When it was obtained (epoch milliseconds; 0 while it is not).
     */
    int64_t obtained;
};

/**
 * A task to schedule.
 */
struct HybridTaskSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it runs.
     */
    HybridOwner owner;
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
    HybridTaskFn run;
    /**
     * Frees `user` when the task is finished or cancelled.
     */
    HybridDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
    /**
     * `owner::ENTITY` tasks: runs once instead of `run` when the task is due and its
     * entity is gone (removed, dead or unloaded), on the owner it was on, then `drop`.
     */
    HybridTaskFn retired;
};

/**
 * A packet listener for `subscribe`.
 */
struct HybridPacketSpec {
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
    HybridPacketFn run;
    /**
     * Frees `user` once the listener is removed and no call is running.
     */
    HybridDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * Where a packet listener writes a replacement body or extra packets.
 */
struct HybridPacketOut {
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
    HybridPacketSetFn set;
    /**
     * Sends another play packet body right before or after this packet, to this
     * connection only and past the packet listeners; in call order, also when the
     * packet is cancelled. Only in the receiver stage of a clientbound play packet:
     * `status::WRONG_PHASE` in a broadcast or serverbound call.
     */
    HybridPacketInsertFn insert;
    /**
     * Puts a transaction right before or after this packet and writes its id. The same
     * rules as `insert`; `status::WRONG_PHASE` without a transaction handler.
     */
    HybridPacketTransactionFn transaction;
};

/**
 * What a packet listener sees.
 */
struct HybridPacketEvent {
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
    HybridBool cancelled;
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
    HybridUuid player;
    /**
     * The packet body: the id as a `VarInt`, then the fields.
     */
    HybridBytes body;
    /**
     * Replaces the body. Monitors must not use it.
     */
    const HybridPacketOut *out;
    /**
     * The connection's remote address; empty in a broadcast call.
     */
    HybridStr address;
};

/**
 * A transaction handler for `subscribe_transactions`.
 */
struct HybridTransactionSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The handler. It runs on the network thread that reads the answer, before the
     * client's packets after it are handled, with a context that owns no world.
     */
    HybridTransactionFn run;
    /**
     * Frees `user` once the handler is removed and no call is running.
     */
    HybridDropFn drop;
    /**
     * Passed to `run` and `drop`.
     */
    void *user;
};

/**
 * A client answered a transaction.
 */
struct HybridTransactionEvent {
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
    HybridUuid player;
    /**
     * Nanoseconds from when the server wrote the transaction to the connection until
     * the answer arrived.
     */
    uint64_t round_trip;
};

/**
 * The world a generator is created for.
 */
struct HybridGenWorld {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Dimension key, e.g. `minecraft:overworld`.
     */
    HybridStr dimension;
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
    HybridStr name;
    /**
     * The id a world passes to a named generator (`plugin:<name>:<id>`); empty without
     * one.
     */
    HybridStr generator_id;
    /**
     * The world's biome keys by numeric biome id (registry order).
     */
    HybridItems_Str biomes;
};

/**
 * The steps of a generator instance: `gen_step` flags.
 */
struct HybridGenStepMask {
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
struct HybridGenChunk {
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
    HybridItemsMut_u32 blocks;
    /**
     * Numeric biome ids (`GenWorld::biomes`) of the 4×4×4 cells, index
     * `((qy * q) + qz) * q + qx` with `q = 4 * (2 * radius + 1)`,
     * `qy = (y - min_y) / 4`. Changes are kept in the biome step, in terrain steps
     * without a built-in terrain part and in the populate step. Empty when the call
     * has none.
     */
    HybridItemsMut_u32 biomes;
};

/**
 * Since 1.5. An existing block entity belonging to one population area.
 */
struct HybridGenBlockEntity {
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
    HybridBlockPos pos;
    /**
     * Block entity type key of the block at this position.
     */
    HybridStr kind;
    /**
     * Uncompressed network NBT (compound tag without a root name).
     */
    HybridBytes nbt;
};

/**
 * A chunk generator.
 */
struct HybridGeneratorSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name (letters, digits, `_`, `-`, `.`); worlds choose it with
     * `generator = "plugin:<name>[:<id>]"`. Ignored with `generator_flag::REPLACE`.
     */
    HybridStr name;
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
    HybridGeneratorCreateFn create;
    /**
     * Destroys an instance.
     */
    HybridGeneratorDestroyFn destroy;
    /**
     * The steps of an instance, asked once after `create`.
     */
    HybridGeneratorStepsFn steps;
    /**
     * Runs the plugin's part of a step right after its built-in part (in its place
     * when that does not run). Called from many threads at once.
     */
    HybridGeneratorStepFn run_step;
    /**
     * The biomes of the plugin's biome step at single cells, for the built-in
     * structures of an instance with its own `BIOMES` part and built-in `STRUCTURES`;
     * null: those ask the built-in biome source. Records that end before this field
     * have none.
     */
    HybridGeneratorBiomesFn biomes;
    /**
     * Since 1.3. Optional population with entities. Older records use `run_step`.
     */
    HybridGeneratorPopulateFn populate;
    /**
     * Since 1.5. Takes precedence over `populate` when present.
     */
    HybridGeneratorPopulateDataFn populate_with_data;
};

/**
 * A chunk populator: runs on generated chunks after a stage of the built-in
 * generation, from many threads at once.
 */
struct HybridPopulatorSpec {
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
    HybridPopulateFn populate;
};

/**
 * Since 1.2. The world whose players a player data store keeps (one per server).
 */
struct HybridPlayerDataWorld {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * `level-name`.
     */
    HybridStr name;
    /**
     * The world's folder.
     */
    HybridStr dir;
};

/**
 * Since 1.2. A player data store: where the server keeps its players' records
 * (`player_record`) instead of its world's files.
 */
struct HybridPlayerDataSpec {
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
    HybridPlayerDataOpenFn open;
    /**
     * Reads a record.
     */
    HybridPlayerDataReadFn read;
    /**
     * Writes a record.
     */
    HybridPlayerDataWriteFn write;
    /**
     * Lists the players with data.
     */
    HybridPlayerDataKnownFn known;
    /**
     * Closes the store; null: nothing to do.
     */
    HybridPlayerDataCloseFn close;
};

/**
 * A plugin another plugin hosts, for `/plugins`, `/version <plugin>` and Query. The host
 * copies every string; names, versions, groups and websites are at most 256 bytes,
 * descriptions and authors 4 KiB.
 */
struct HybridHostedPlugin {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * 1 when the hosted plugin is enabled.
     */
    HybridBool enabled;
    /**
     * The section `/plugins` lists it under.
     */
    HybridStr group;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * Its version.
     */
    HybridStr version;
    /**
     * Its description; may be empty.
     */
    HybridStr description;
    /**
     * Its authors, separated by `, `; may be empty.
     */
    HybridStr authors;
    /**
     * Its website; may be empty.
     */
    HybridStr website;
};

/**
 * Since 1.1. A plugin a plugin runs inside itself (`add_child`). The host copies
 * every string, with the limits of `HostedPlugin`.
 */
struct HybridChildPlugin {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its id: unique among all plugins, `a-z`, `0-9`, `_` and `-`, at most 64 bytes.
     */
    HybridStr id;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * Its version.
     */
    HybridStr version;
    /**
     * Its description; may be empty.
     */
    HybridStr description;
    /**
     * Its authors, separated by `, `; may be empty.
     */
    HybridStr authors;
    /**
     * Its website; may be empty.
     */
    HybridStr website;
    /**
     * The section `/plugins` lists it under (`WASM`); empty: with the native plugins.
     */
    HybridStr group;
    /**
     * Bits of `plugin_flag` for its calls (`REGION_SAFE`).
     */
    uint32_t flags;
    /**
     * The SHA-256 of its code as lowercase hex, for crash reports; may be empty.
     */
    HybridStr sha256;
};

/**
 * Since 1.2. What a plugin tells when the server hangs (`set_hang_report`).
 */
struct HybridHangReport {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Writes the report as UTF-8 text into the sink.
     */
    HybridHangReportFn write;
    /**
     * Frees `user` when the report is replaced, cleared or the plugin removed.
     */
    HybridDropFn drop;
    /**
     * Passed to `write` and `drop`.
     */
    void *user;
};

/**
 * What the Bedrock frontend knows about a player (`player`).
 */
struct HybridBedrockPlayer {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The Xbox user id; empty when not authenticated.
     */
    HybridStr xuid;
    /**
     * The gamertag.
     */
    HybridStr username;
    /**
     * The name the player has on the Java side.
     */
    HybridStr java_name;
    /**
     * The game version, e.g. `1.26.60`.
     */
    HybridStr version;
    /**
     * The language, e.g. `en_US`.
     */
    HybridStr language;
    /**
     * The device model.
     */
    HybridStr device_model;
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
struct HybridLootParams {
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
    HybridVec3 origin;
    /**
     * The looted entity (`loot_flag::ENTITY`).
     */
    HybridUuid entity;
    /**
     * The killing player (`loot_flag::KILLER`).
     */
    HybridUuid killer;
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
struct HybridRaidInfo {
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
    HybridBlockPos center;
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
    HybridBool started;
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
struct HybridMapInfo {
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
    HybridKey dimension;
};

/**
 * Transformers of one structure part (`Worldgen`'s `transform`).
 */
struct HybridStructureTransformer {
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
    HybridTransformBlockFn block;
    /**
     * The entity transformer; none: entities are added as they are.
     */
    HybridTransformEntityFn entity;
    /**
     * Called once with `user` when the part is placed or its placing is given up.
     */
    HybridDropFn drop;
};

/**
 * A boss bar of a plugin (`Client::bar_create`, `Client::bar_set`).
 */
struct HybridBarSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name.
     */
    HybridText name;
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
struct HybridObjectiveSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name (no spaces).
     */
    HybridStr name;
    /**
     * Its display name.
     */
    HybridText display;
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
    HybridText format_value;
};

/**
 * A score of a board (`Client::board_score`).
 */
struct HybridScoreSpec {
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
    HybridText display;
    /**
     * One of `number_format` (`hybrid.scoreboard`); `NONE` takes the objective's.
     */
    uint32_t number_format;
    /**
     * The number format's value, as in `ObjectiveSpec::format_value`.
     */
    HybridText format_value;
};

/**
 * A team of a board (`Client::board_team`); the options take their `/team modify`
 * forms.
 */
struct HybridTeamSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its name.
     */
    HybridStr name;
    /**
     * Its display name; empty: its name.
     */
    HybridText display;
    /**
     * The prefix of members' names.
     */
    HybridText prefix;
    /**
     * The suffix of members' names.
     */
    HybridText suffix;
    /**
     * The colour name, or empty or `reset` for none.
     */
    HybridStr color;
    /**
     * Bits of `team_flag`.
     */
    uint32_t flags;
    /**
     * `nametagVisibility` (`always`, `never`, `hideForOtherTeams`,
     * `hideForOwnTeam`); empty: `always`.
     */
    HybridStr nametag_visibility;
    /**
     * `deathMessageVisibility`, as `nametag_visibility`.
     */
    HybridStr death_message_visibility;
    /**
     * `collisionRule` (`always`, `never`, `pushOtherTeams`, `pushOwnTeam`); empty:
     * `always`.
     */
    HybridStr collision_rule;
};

/**
 * A world border one player sees (`Client::set_border`). It only shows: the server
 * keeps the world's border for damage and movement.
 */
struct HybridClientBorder {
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
struct HybridAnimationSpec {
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
struct HybridLevelEventSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Where it happens.
     */
    HybridBlockPos pos;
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
struct HybridLookSpec {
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
    HybridVec3 pos;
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
struct HybridShownEffect {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its mob effect (`data.key` of e.g. `minecraft:speed`).
     */
    HybridKey effect;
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
struct HybridFakeEntitySpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its entity type (`data.key` of e.g. `minecraft:text_display`).
     */
    HybridKey kind;
    /**
     * Its UUID; `Uuid::NIL` for a random one. A fake player (kind
     * `minecraft:player`) takes the UUID of a tab list entry (`Client::tab_entry`),
     * whose profile gives it its name and skin.
     */
    HybridUuid uuid;
    /**
     * Where it is.
     */
    HybridLocation at;
    /**
     * Its saved data as binary NBT (a compound as `/summon` takes it, e.g. `text`,
     * `billboard`, `CustomName`, `Glowing`, `item`, `block_state`); empty for none.
     * The position, rotation, UUID and type come from this record.
     */
    HybridBytes nbt;
    /**
     * The distance in blocks within which a viewer sees it; 0 for the server's entity
     * view distance.
     */
    double range;
};

/**
 * A tab list entry of a plugin (`Client::tab_entry`).
 */
struct HybridTabEntry {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The entry's UUID (its profile's); not the UUID of an online player.
     */
    HybridUuid uuid;
    /**
     * The profile name, up to 16 characters.
     */
    HybridStr name;
    /**
     * The profile properties, a JSON array of `{"name", "value", "signature"}`
     * (`textures` carries the skin); empty for none.
     */
    HybridStr properties;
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
    HybridText display_name;
    /**
     * The order in the list (higher first).
     */
    int32_t order;
};

/**
 * A cursor (decoration) of a map update (`MapUpdate::cursors`).
 */
struct HybridMapCursor {
    /**
     * Its type (`data.key` of a `minecraft:map_decoration_type`, e.g.
     * `minecraft:player`).
     */
    HybridKey kind;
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
    HybridText name;
};

/**
 * What a map canvas shows its viewers (`Client::map_update`).
 */
struct HybridMapUpdate {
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
    HybridItems_u8 colors;
    /**
     * The cursors (`map_update_flag::CURSORS`).
     */
    HybridItems_MapCursor cursors;
};

/**
 * A link of the pause menu (`Client::server_links`).
 */
struct HybridServerLink {
    /**
     * One of `server_link`.
     */
    uint32_t kind;
    /**
     * The label of a `server_link::CUSTOM` link.
     */
    HybridText label;
    /**
     * The URL.
     */
    HybridStr url;
};

/**
 * How to place a template (`Structures::place`).
 */
struct HybridPlaceSpec {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * The block of the template's origin (its lowest corner before rotating).
     */
    HybridBlockPos pos;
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
struct HybridTemplateInfo {
    /**
     * Size of this record in bytes.
     */
    uint32_t size;
    /**
     * Its size in blocks on each axis.
     */
    HybridBlockPos extent;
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
struct HybridTrimWorld {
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
    HybridBool plugin_generator;
    /**
     * Bytes free on the disk of the undo stores; `u64::MAX` when the system does not
     * tell.
     */
    uint64_t free_bytes;
    /**
     * Non-zero when backups are set up: `Trim::backup` makes one.
     */
    HybridBool backups;
};

/**
 * A region of a dimension (32 by 32 chunks).
 */
struct HybridTrimRegion {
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
struct HybridTrimChunk {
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
struct HybridTrimArea {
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
struct HybridTrimRemoved {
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
    HybridBool gone;
};

/**
 * What `Trim::restore` did.
 */
struct HybridTrimRestored {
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
    HybridBool damaged;
    /**
     * Non-zero when the world's owner is gone: nothing was put back.
     */
    HybridBool gone;
};

/**
 * A trim in the undo store of a world (`Trim::runs`).
 */
struct HybridTrimRun {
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
 * The plugin's folder, the other plugins and services.
 */
/* Tier: core. */
#define HYBRID_LIFECYCLE_NAME "hybrid.lifecycle"
#define HYBRID_LIFECYCLE_MAJOR 1
#define HYBRID_LIFECYCLE_MINOR 1
struct HybridLifecycle {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The plugin's data folder (`plugins/<id>/`), created by the host.
     */
    HybridStatus (*data_dir)(HybridPluginId plugin, HybridStrBuf *out);
    /**
     * The enabled plugins in load order.
     */
    HybridStatus (*plugins)(HybridPluginId plugin, const HybridListSink_PluginEntry *out);
    /**
     * Offers a service to other plugins: a table of functions (any `repr(C)` record,
     * static or alive until withdrawn) under a name and version; replaces the plugin's
     * earlier offer of that name.
     */
    HybridStatus (*provide_service)(HybridPluginId plugin, HybridStr name, uint32_t version, const void *table);
    /**
     * Withdraws a service of the plugin.
     */
    HybridStatus (*withdraw_service)(HybridPluginId plugin, HybridStr name);
    /**
     * The newest table offered under a name; `status::NOT_FOUND` when nobody offers it.
     */
    HybridStatus (*find_service)(HybridPluginId plugin, HybridStr name, HybridServiceInfo *out);
    /**
     * Since 1.1. Holds an empty server awake (`performance.sleep`) while `awake` is true:
     * for work of a plugin that a sleep would interrupt (a running job), also of a plugin
     * that is otherwise `sleep-safe`. A disabled plugin holds nothing.
     */
    HybridStatus (*keep_awake)(HybridPluginId plugin, HybridBool awake);
};

/**
 * Configuration, rules, registries, tags, keys and data packs.
 */
/* Tier: core. */
#define HYBRID_DATA_NAME "hybrid.data"
#define HYBRID_DATA_MAJOR 1
#define HYBRID_DATA_MINOR 8
struct HybridData {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Loads `config.toml` from the data folder; writes `defaults` there first when the
     * file does not exist. Keys are read with the `config_*` functions.
     */
    HybridStatus (*config_load)(HybridPluginId plugin, HybridStr defaults);
    /**
     * A string value (dotted key, e.g. `messages.join`).
     */
    HybridStatus (*config_string)(HybridPluginId plugin, HybridStr key, HybridStrBuf *out);
    /**
     * An integer value.
     */
    HybridStatus (*config_int)(HybridPluginId plugin, HybridStr key, int64_t *out);
    /**
     * A float value (integers are converted).
     */
    HybridStatus (*config_float)(HybridPluginId plugin, HybridStr key, double *out);
    /**
     * A boolean value (0 or 1).
     */
    HybridStatus (*config_bool)(HybridPluginId plugin, HybridStr key, HybridBool *out);
    /**
     * A value as TOML text (also lists and tables).
     */
    HybridStatus (*config_toml)(HybridPluginId plugin, HybridStr key, HybridStrBuf *out);
    /**
     * Sets a key to a value in TOML (`5`, `"text"`, `[1, 2]`); dotted keys create tables.
     */
    HybridStatus (*config_set)(HybridPluginId plugin, HybridStr key, HybridStr toml);
    /**
     * Writes the loaded configuration to `config.toml`.
     */
    HybridStatus (*config_save)(HybridPluginId plugin);
    /**
     * The value of a `hybrid.toml` rule as TOML text (e.g.
     * `chat.max-pending-messages`).
     */
    /* Tier: extension. */
    HybridStatus (*server_rule)(HybridPluginId plugin, HybridStr name, HybridStrBuf *out);
    /**
     * The key of a name (`minecraft:stone`; without a namespace `minecraft`): the same key
     * for the same name until the server stops. Any well-formed name has a key, known to the
     * game or not.
     */
    HybridStatus (*key)(HybridPluginId plugin, HybridStr name, HybridKey *out);
    /**
     * The name of a key.
     */
    HybridStatus (*key_name)(HybridPluginId plugin, HybridKey key, HybridStrBuf *out);
    /**
     * The entry names of a registry (e.g. `minecraft:enchantment`), static or loaded from
     * the data packs, in protocol id order; `status::NOT_FOUND` for an unknown registry.
     */
    HybridStatus (*registry_entries)(HybridPluginId plugin, HybridStr registry, const HybridListSink_Str *out);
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
     */
    HybridStatus (*registry_entry)(HybridPluginId plugin, HybridStr registry, HybridStr entry, HybridStrBuf *out);
    /**
     * The tag names of a registry loaded from the data packs.
     */
    HybridStatus (*registry_tags)(HybridPluginId plugin, HybridStr registry, const HybridListSink_Str *out);
    /**
     * The entries of a tag of a registry (resolved); `status::NOT_FOUND` for an unknown
     * registry or tag.
     */
    HybridStatus (*tag_entries)(HybridPluginId plugin, HybridStr registry, HybridStr tag, const HybridListSink_Str *out);
    /**
     * The world's `datapacks` folder.
     */
    HybridStatus (*data_pack_dir)(HybridPluginId plugin, HybridStrBuf *out);
    /**
     * The selected data packs in load order (`vanilla`, a feature pack's name,
     * `file/<name>` for a pack in the folder), as in `level.dat`.
     */
    HybridStatus (*data_packs)(HybridPluginId plugin, const HybridListSink_Str *out);
    /**
     * Static facts of a block type; `status::NOT_FOUND` for an unknown block.
     */
    HybridStatus (*block_type)(HybridPluginId plugin, HybridKey block, HybridBlockTypeInfo *out);
    /**
     * Static facts of an item type; `status::NOT_FOUND` for an unknown item.
     */
    HybridStatus (*item_type)(HybridPluginId plugin, HybridKey item, HybridItemTypeInfo *out);
    /**
     * Since 1.1. Static facts of a block state (light, map colour, piston reaction,
     * sounds, flags), as `BlockData` reports them.
     */
    HybridStatus (*block_state_info)(HybridPluginId plugin, HybridBlockState state, HybridBlockStateInfo *out);
    /**
     * Since 1.3. Static facts of an entity type (`minecraft:entity_type`);
     * `status::NOT_FOUND` for an unknown type.
     */
    HybridStatus (*entity_type)(HybridPluginId plugin, HybridKey kind, HybridEntityTypeInfo *out);
    /**
     * Since 1.3. Static facts of an attribute (`minecraft:attribute`);
     * `status::NOT_FOUND` for an unknown attribute.
     */
    HybridStatus (*attribute)(HybridPluginId plugin, HybridKey attribute, HybridAttributeInfo *out);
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
    HybridStatus (*modify_registry)(HybridPluginId plugin, const HybridRegistryModifierSpec *spec);
    /**
     * Since 1.8. What the server is: Minecraft and data version, protocol, its name and
     * version; one element.
     */
    HybridStatus (*game)(HybridPluginId plugin, const HybridListSink_GameInfo *out);
};

/**
 * Subscribing to events, and plugin events.
 */
/* Tier: core. */
#define HYBRID_EVENTS_NAME "hybrid.events"
#define HYBRID_EVENTS_MAJOR 1
#define HYBRID_EVENTS_MINOR 35
struct HybridEvents {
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
    HybridStatus (*subscribe)(HybridPluginId plugin, const HybridSubscribeSpec *spec, uint64_t *out);
    /**
     * Removes a handler by its handle, at any time; calls that are running finish first.
     */
    HybridStatus (*unsubscribe)(HybridPluginId plugin, uint64_t handler);
    /**
     * The event kind of a plugin event name (e.g. `economy:balance_change`): the same kind
     * for the same name in every plugin, from `event::FIRST_CUSTOM` on.
     */
    HybridStatus (*kind_of)(HybridPluginId plugin, HybridStr name, uint32_t *out);
    /**
     * Fires a plugin event (`CustomEvent`) to the handlers of its kind on the calling
     * thread (not to the firing plugin's own); `ctx` (may be null) is the caller's
     * context, whose subjects the handlers may touch. Writes whether a handler cancelled
     * it.
     */
    HybridStatus (*fire)(HybridPluginId plugin, HybridContext *ctx, uint32_t kind, HybridBytes data, HybridBool *out);
    /**
     * Since 1.25. The built-in event kinds the server fires, in ascending order; the
     * others never arrive. Plugin events (`Events::kind_of`) always do.
     */
    HybridStatus (*fired_kinds)(HybridPluginId plugin, const HybridListSink_u32 *out);
    /**
     * Since 1.28. In an event handler (`ctx` its context): when no other plugin's handler
     * runs after it in this dispatch, skips the plugin's own handlers still to come and
     * writes true; the handler does their work itself, at once (a plugin subscribed once
     * per priority, so that other plugins' handlers run between its stages, runs all its
     * stages in one call; it keeps a `MONITOR` stage from changing whether the event is
     * cancelled itself). Writes false otherwise and changes nothing.
     */
    /* Tier: extension. */
    HybridStatus (*take_stages)(HybridPluginId plugin, HybridContext *ctx, HybridBool *out);
    /**
     * Since 1.33. Fires a voice chat event (`kind` one of `event::VOICE_CONNECTED`,
     * `event::VOICE_DISCONNECTED` and `event::VOICE_SPEAK`, `VoiceEvent`) for
     * `player` to the handlers of every plugin, on the calling thread and on no owner:
     * the voice chat plugin tells the others about its players. Writes whether a handler
     * cancelled it (only `VOICE_SPEAK` may be). Costs one mask check while no plugin
     * listens. `crate::status::INVALID_ARGUMENT` for another kind.
     */
    /* Tier: extension. */
    HybridStatus (*fire_voice)(HybridPluginId plugin, uint32_t kind, HybridUuid player, HybridBool whispering, HybridBool *out);
};

/**
 * Command trees, running commands and permissions.
 */
/* Tier: core. */
#define HYBRID_COMMANDS_NAME "hybrid.commands"
#define HYBRID_COMMANDS_MAJOR 1
#define HYBRID_COMMANDS_MINOR 6
struct HybridCommands {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds a command tree, also after `load`: the server adds the trees registered during
     * a tick at its next tick and sends every player its command tree again. A top-level
     * name of a server command replaces it (the server's stays as `minecraft:<name>`), one
     * of an earlier plugin is skipped; trees cannot be removed (hide them with a node
     * permission the permission provider denies).
     */
    HybridStatus (*add)(HybridPluginId plugin, const HybridCommandSpec *spec);
    /**
     * Runs a command line (without `/`) as the console in the next global phase.
     */
    HybridStatus (*run_console)(HybridPluginId plugin, HybridStr line);
    /**
     * Sends an online player its command tree again (after its permissions changed);
     * `status::NOT_FOUND` for a player who is offline.
     */
    HybridStatus (*update)(HybridPluginId plugin, HybridUuid player);
    /**
     * Registers a permission node with who has it when no provider decides (from
     * `permission_default`); `node.*` patterns are not expanded.
     */
    HybridStatus (*register_permission)(HybridPluginId plugin, HybridStr node, uint32_t fallback);
    /**
     * Whether a player has a permission node (0 or 1): the permission provider's answer,
     * else the node's default.
     */
    HybridStatus (*has_permission)(HybridPluginId plugin, HybridUuid player, HybridStr node, HybridBool *out);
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
    HybridStatus (*run)(HybridContext *ctx, HybridWorldHandle world, const HybridSender *sender, HybridStr line, HybridCommandResult *out);
    /**
     * (1.2) The top-level commands of the server's command tree (Vanilla's, the
     * server's and the plugins' added so far) in registration order, with the permission
     * nodes they are checked by (Bukkit's `minecraft.command.<name>` for Vanilla's).
     */
    HybridStatus (*server_commands)(HybridPluginId plugin, const HybridListSink_ServerCommand *out);
    /**
     * Since 1.4. Grants (`value` non-zero) or denies a permission node to an online
     * player for `ticks` server ticks (0: until revoked or the player leaves), as Bukkit's
     * `PermissionAttachment`: the host answers `has_permission` and the checks of command
     * nodes from the newest grant of the node before it asks the permission provider.
     * The player gets its command tree again and `PERMISSIONS_CHANGED` fires. Writes the
     * grant's handle; the plugin's grants end when it is disabled.
     * `status::NOT_FOUND` for a player who is offline.
     */
    HybridStatus (*grant)(HybridPluginId plugin, HybridUuid player, HybridStr node, HybridBool value, uint32_t ticks, uint64_t *out);
    /**
     * Since 1.4. Ends a grant of the plugin (the player gets its command tree again and
     * `PERMISSIONS_CHANGED` fires); `status::NOT_FOUND` for one that ended already.
     */
    HybridStatus (*revoke)(HybridPluginId plugin, uint64_t grant);
    /**
     * Since 1.4. Removes a top-level command the plugin added (a server command it
     * replaced comes back under its name); every player gets its command tree again.
     * Writes whether the plugin had a command of that name.
     */
    HybridStatus (*remove)(HybridPluginId plugin, HybridStr name, HybridBool *out);
    /**
     * Since 1.5. The command storage compound of an id (`CommandStorage.get`, what
     * `/data get storage` reads): uncompressed NBT with a named root compound, an empty
     * one when the id has none. `status::INVALID` for an id that is no resource location.
     */
    HybridStatus (*storage)(HybridPluginId plugin, HybridStr id, const HybridByteSink *out);
    /**
     * Since 1.5. Replaces the command storage compound of an id (`CommandStorage.set`,
     * saved with the world): `nbt` is uncompressed NBT with a named root compound, an
     * empty one removes the id. `status::INVALID` for an id that is no resource location
     * or data that is no compound.
     */
    HybridStatus (*set_storage)(HybridPluginId plugin, HybridStr id, HybridBytes nbt);
    /**
     * Since 1.5. The ids of the command storage that hold a compound
     * (`CommandStorage.keys`).
     */
    HybridStatus (*storage_keys)(HybridPluginId plugin, const HybridListSink_Str *out);
};

/**
 * Online players.
 */
/* Tier: core. */
#define HYBRID_PLAYERS_NAME "hybrid.players"
#define HYBRID_PLAYERS_MAJOR 1
#define HYBRID_PLAYERS_MINOR 20
struct HybridPlayers {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The online players.
     */
    HybridStatus (*online)(HybridPluginId plugin, const HybridListSink_Uuid *out);
    /**
     * The UUID of an online player by name (case-insensitive); `status::NOT_FOUND` for
     * none.
     */
    HybridStatus (*find)(HybridPluginId plugin, HybridStr name, HybridUuid *out);
    /**
     * A player's name.
     */
    HybridStatus (*name)(HybridPluginId plugin, HybridUuid player, HybridStrBuf *out);
    /**
     * What the server knows about an online player.
     */
    HybridStatus (*info)(HybridPluginId plugin, HybridUuid player, HybridPlayerInfo *out);
    /**
     * What the server knows about an online player's client (one element).
     */
    /* Tier: extension. */
    HybridStatus (*client)(HybridPluginId plugin, HybridUuid player, const HybridListSink_ClientInfo *out);
    /**
     * Sends a system message.
     */
    HybridStatus (*send_message)(HybridPluginId plugin, HybridUuid player, HybridText message);
    /**
     * Shows a text above the player's hotbar.
     */
    HybridStatus (*send_action_bar)(HybridPluginId plugin, HybridUuid player, HybridText text);
    /**
     * Shows a title and subtitle.
     */
    HybridStatus (*send_title)(HybridPluginId plugin, HybridUuid player, const HybridTitleSpec *title);
    /**
     * Sets the header and footer of the player's player list; empty texts remove them.
     */
    HybridStatus (*set_tab_list)(HybridPluginId plugin, HybridUuid player, HybridText header, HybridText footer);
    /**
     * Plays a sound to the player.
     */
    HybridStatus (*play_sound)(HybridPluginId plugin, HybridUuid player, const HybridSoundSpec *sound);
    /**
     * Stops a sound (empty: all) of a category (`sound_source`, `ANY` for all).
     */
    HybridStatus (*stop_sound)(HybridPluginId plugin, HybridUuid player, HybridStr sound, uint32_t source);
    /**
     * Shows particles to the player.
     */
    HybridStatus (*spawn_particle)(HybridPluginId plugin, HybridUuid player, const HybridParticleSpec *particles);
    /**
     * Disconnects the player with a reason.
     */
    HybridStatus (*kick)(HybridPluginId plugin, HybridUuid player, HybridText reason);
    /**
     * Sends the player to another server (host and port); the server must accept
     * transfers.
     */
    HybridStatus (*transfer)(HybridPluginId plugin, HybridUuid player, HybridStr host, uint32_t port);
    /**
     * Moves the player to a place in any loaded world, from any thread (between the ticks
     * of its world; to another world like `/tp`, with the teleport event).
     */
    HybridStatus (*move_to)(HybridPluginId plugin, HybridUuid player, const HybridLocation *to);
    /**
     * The saved data of a player (`players/data/<uuid>.dat`, or `.dat_old` when that is
     * missing or damaged), upgraded to this version's format, after the server's queued
     * writes of it: uncompressed NBT with a named root compound. For an online player it
     * is the last save, not the live state. `status::NOT_FOUND` when the player has
     * none. Reads the file on the calling thread.
     */
    HybridStatus (*saved_data)(HybridPluginId plugin, HybridUuid player, const HybridByteSink *out);
    /**
     * Changes the saved data of an offline player: the top-level keys of `nbt`
     * (uncompressed, a named root compound in this version's format) replace those of the
     * file. `status::WRONG_PHASE` while the player is online or joining.
     */
    HybridStatus (*save_data)(HybridPluginId plugin, HybridUuid player, HybridBytes nbt);
    /**
     * The player's movement state.
     */
    HybridStatus (*state)(HybridContext *ctx, HybridUuid player, HybridPlayerState *out);
    /**
     * A statistic by its scoreboard criteria name (e.g.
     * `minecraft.custom:minecraft.play_time`); 0 for one it never counted,
     * `status::NOT_FOUND` for an unknown statistic.
     */
    HybridStatus (*statistic)(HybridContext *ctx, HybridUuid player, HybridStr name, int32_t *out);
    /**
     * Sets a statistic (0 or more), as Vanilla's `setValue`.
     */
    HybridStatus (*set_statistic)(HybridContext *ctx, HybridUuid player, HybridStr name, int32_t value);
    /**
     * Whether the player has completed an advancement (0 or 1).
     */
    HybridStatus (*advancement_done)(HybridContext *ctx, HybridUuid player, HybridStr advancement, HybridBool *out);
    /**
     * Grants (non-zero) or revokes an advancement's criterion (empty: all of it), as
     * `/advancement only`.
     */
    HybridStatus (*set_advancement)(HybridContext *ctx, HybridUuid player, HybridStr advancement, HybridStr criterion, HybridBool granted);
    /**
     * Since 1.1. Hides an entity from the player (non-zero) or shows it again
     * (`Player.hideEntity` / `showEntity`), in any world, also one whose
     * `super::entities::prop::VISIBLE_BY_DEFAULT` is off. Kept with the player while it
     * is online; the entity leaves or enters the player's view with the next tick. Since
     * 1.4 a hidden player also leaves the viewer's player list, also when it joins later.
     */
    HybridStatus (*set_entity_hidden)(HybridContext *ctx, HybridUuid player, HybridUuid entity, HybridBool hidden);
    /**
     * Since 1.2. Shows the player a dialog, as `/dialog show`: a registered dialog's id
     * (e.g. `minecraft:server_links`) or an inline dialog definition as SNBT (a compound,
     * as `/dialog show` takes it); `status::NOT_FOUND` for an unknown id,
     * `status::INVALID` for SNBT that does not parse.
     */
    HybridStatus (*show_dialog)(HybridContext *ctx, HybridUuid player, HybridStr dialog);
    /**
     * Since 1.2. Closes the player's dialog, as `/dialog clear`.
     */
    HybridStatus (*clear_dialog)(HybridContext *ctx, HybridUuid player);
    /**
     * Since 1.3. The player says `text` in chat (Bukkit's `Player.chat`) as an unsigned
     * message: the chat event, then everyone sees it like the player's own. Not for
     * commands; at most 256 characters, without illegal characters.
     */
    HybridStatus (*chat)(HybridContext *ctx, HybridUuid player, HybridStr text);
    /**
     * Since 1.4. Shows the player other block states than the world's
     * (`Player.sendBlockChange(s)`), at most 4096 per call; the next real change of a
     * block, or the chunk sent again, shows the world's again.
     */
    HybridStatus (*send_block_changes)(HybridPluginId plugin, HybridUuid player, HybridItems_BlockChange changes);
    /**
     * Since 1.4. Shows the player a sign's text at a block (`Player.sendSignChange`); its
     * client shows it only where it sees a sign of that kind.
     */
    HybridStatus (*send_sign)(HybridPluginId plugin, HybridUuid player, HybridBlockPos pos, const HybridSignSpec *sign);
    /**
     * Since 1.4. Shows the player other equipment of an entity by its network id
     * (`super::entities::prop::NETWORK_ID`; `Player.sendEquipmentChange`), until the
     * entity's equipment changes or it comes into view again.
     */
    HybridStatus (*send_equipment)(HybridPluginId plugin, HybridUuid player, int32_t entity, HybridItems_EquipmentItem items);
    /**
     * Since 1.4. Asks the client to load a resource pack (`Player.addResourcePack`); its
     * answers come as `PLAYER_RESOURCE_PACK` events.
     */
    HybridStatus (*push_resource_pack)(HybridPluginId plugin, HybridUuid player, const HybridResourcePackSpec *pack);
    /**
     * Since 1.4. Unloads a resource pack by its id from the client, or every one with
     * `all` non-zero (`Player.removeResourcePack(s)`).
     */
    HybridStatus (*pop_resource_pack)(HybridPluginId plugin, HybridUuid player, HybridUuid id, HybridBool all);
    /**
     * Since 1.4. The name the player list shows for the player (`setPlayerListName`), for
     * every player and those that join later; an empty text shows its name again.
     */
    HybridStatus (*set_list_name)(HybridPluginId plugin, HybridUuid player, HybridText name);
    /**
     * Since 1.4. The player's place in the player list (`setPlayerListOrder`): higher
     * numbers come first, 0 by default.
     */
    HybridStatus (*set_list_order)(HybridPluginId plugin, HybridUuid player, int32_t order);
    /**
     * Since 1.4. The ticks left of an item cooldown group (`use_cooldown` group or item id,
     * e.g. `minecraft:ender_pearl`); 0 for none.
     */
    HybridStatus (*cooldown)(HybridContext *ctx, HybridUuid player, HybridStr group, int32_t *out);
    /**
     * Since 1.4. Starts an item cooldown of a group for that many ticks, or ends it with 0
     * (`Player.setCooldown`); the client shows it.
     */
    HybridStatus (*set_cooldown)(HybridContext *ctx, HybridUuid player, HybridStr group, int32_t ticks);
    /**
     * Since 1.4. Opens a written or writable book's screen (`Player.openBook`) without
     * changing the player's items: the client is shown the book in the main hand for the
     * moment it opens. A written book's texts are resolved for the player first.
     */
    HybridStatus (*open_book)(HybridContext *ctx, HybridUuid player, HybridItemStack book);
    /**
     * Since 1.4. Opens the sign editor at a block for a side (`Player.openSign`). A sign
     * of the world there accepts the player's edit (with the `SIGN_CHANGE` event);
     * at a block that is no sign the client only shows its editor (a sign sent with
     * `send_block_changes` and `send_sign`) and the edit comes only to packet listeners.
     */
    HybridStatus (*open_sign)(HybridContext *ctx, HybridUuid player, HybridBlockPos pos, HybridBool front);
    /**
     * Since 1.5. When a player played, online or offline (from its saved data, read on
     * the calling thread); `status::NOT_FOUND` for an offline player without saved data
     * (one that never played).
     */
    HybridStatus (*play_times)(HybridPluginId plugin, HybridUuid player, HybridPlayTimes *out);
    /**
     * Since 1.6. Changes the player's profile name and properties (Paper's
     * `setPlayerProfile`; `properties` a JSON array of `{"name", "value", "signature"}`,
     * `textures` carries the skin, as for NPCs): everyone gets the player's tab list entry
     * again and the players that see it see it spawn again with the new skin. Its own
     * client keeps the skin it shows the player in third person until it changes worlds
     * or joins again. Not saved; the UUID stays.
     */
    HybridStatus (*set_profile)(HybridContext *ctx, HybridUuid player, HybridStr name, HybridStr properties);
    /**
     * Since 1.7. Opens the trading screen of the villager or wandering trader `merchant`
     * of the player's world for the player with its offers (Paper's
     * `HumanEntity.openMerchant(villager, force)`): it trades as at the villager, without
     * the interaction's checks, statistic and special prices. With `force` a player
     * trading with it now leaves its screen first. `status::NOT_FOUND` for an unknown
     * player or entity, `status::INVALID_ARGUMENT` for an entity that is no villager or
     * wandering trader, `status::DENIED` when it trades already and `force` is not set.
     */
    HybridStatus (*open_merchant)(HybridContext *ctx, HybridUuid player, HybridUuid merchant, HybridBool force);
    /**
     * Since 1.8. The chunks the player's client has now (sent and not forgotten since),
     * each as `x & 0xffffffff | z << 32` (Paper's `getSentChunkKeys`).
     */
    HybridStatus (*sent_chunks)(HybridContext *ctx, HybridUuid player, const HybridListSink_i64 *out);
    /**
     * Since 1.9. Where an online player is, from any thread and without waiting for its
     * world: what the world published at the end of its last tick (at most one tick
     * old). For threads off the tick such as a voice chat's audio or a web map's HTTP
     * threads. `status::NOT_FOUND` for a player that is not online or not in a world
     * yet.
     */
    HybridStatus (*position)(HybridPluginId plugin, HybridUuid player, HybridPlayerPosition *out);
    /**
     * Since 1.9. `position` of every online player that is in a world, in one call.
     */
    HybridStatus (*positions)(HybridPluginId plugin, const HybridListSink_PlayerPosition *out);
    /**
     * Since 1.10. The name chat messages show for the player (Bukkit's display name,
     * `Player.displayName`): its chat, `/me`, `/say`, `/msg` (as sender and target) and
     * `/teammsg` bind it instead of its name in its team's format; death, advancement and
     * join messages keep that. An empty text shows its name again. Not saved; gone when
     * the player leaves.
     */
    HybridStatus (*set_display_name)(HybridPluginId plugin, HybridUuid player, HybridText name);
    /**
     * Since 1.11. The properties of an online player's profile (Paper's
     * `getPlayerProfile().getProperties()`): a JSON array of `{"name", "value",
     * "signature"}` (no `signature` for unsigned ones, `[]` for none), the format
     * `set_profile` takes and shows at once. `textures` carries the skin from the
     * session server or the proxy. `status::NOT_FOUND` for a player that is not online.
     */
    HybridStatus (*profile_properties)(HybridPluginId plugin, HybridUuid player, HybridStrBuf *out);
    /**
     * Since 1.12. Reads the online player's saved data again over it (Paper's
     * `Player.loadData`, `Entity.load` of its data file, after the server's queued writes
     * of it): motion, on-ground, rotation, the survival state (health, food, experience,
     * effects, attributes, abilities, respawn point, ...), inventory, equipment, selected
     * slot, ender chest, recipe book, tags and persistent data replace the live ones.
     * Game modes, statistics and advancements stay (they are read at the join only), the
     * player stays in its world; a saved position other than the live one moves the
     * player there as the server corrects a client that is elsewhere (a teleport of cause
     * `UNKNOWN` with its event). Clients learn the changes as the server's ticks send
     * them. Nothing changes for a player without saved data. Reads the file on the
     * calling thread. `status::NOT_FOUND` for a player not in this world.
     */
    HybridStatus (*load_data)(HybridContext *ctx, HybridUuid player);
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
    HybridStatus (*refresh)(HybridContext *ctx, HybridUuid player, HybridBool respawn);
    /**
     * Since 1.14. Writes the online player's data file from its live state now (Paper's
     * `Player.saveData`, `PlayerDataStorage.save`): position, rotation, game mode and
     * what `load_data` reads; statistics and advancements are not part
     * of it. Returns after the data file has been written.
     * `status::NOT_FOUND` for a player not in this world.
     */
    HybridStatus (*save_live)(HybridContext *ctx, HybridUuid player);
    /**
     * Since 1.15. Every player with saved data in the default world
     * (`players/data/<uuid>.dat`, Bukkit's `getOfflinePlayers`), online ones included,
     * in one call; reads the folder, not the files, on the calling thread. `play_times`
     * and `saved_data` tell more of one.
     */
    HybridStatus (*known)(HybridPluginId plugin, const HybridListSink_KnownPlayer *out);
    /**
     * Since 1.16. Sends a chat message the player's client shows as chat of a chat type
     * (Adventure's `sendMessage(message, ChatType.Bound)`): unsigned, decorated by the
     * type's translation with the sender's name and, for types that have one, the
     * target's. `status::NOT_FOUND` for an unknown chat type.
     */
    HybridStatus (*send_chat)(HybridPluginId plugin, HybridUuid player, const HybridChatSpec *chat);
    /**
     * Since 1.16. The player's client removes a signed chat message it shows (Paper's
     * `deleteMessage`): `signature` the message's 256-byte signature.
     * `status::INVALID` for another length.
     */
    HybridStatus (*delete_chat)(HybridPluginId plugin, HybridUuid player, HybridBytes signature);
    /**
     * Since 1.17. Sends the open menu, including the carried stack, again.
     */
    HybridStatus (*resend_inventory)(HybridContext *ctx, HybridUuid player);
    /**
     * Since 1.17. Requests a dead player's respawn through the normal client request path.
     */
    HybridStatus (*request_respawn)(HybridContext *ctx, HybridUuid player);
    /**
     * Since 1.17. Entity the player spectates, `NOT_FOUND` for the player's own view.
     */
    HybridStatus (*spectator_target)(HybridContext *ctx, HybridUuid player, HybridUuid *out);
    /**
     * Since 1.18. Moves a player to another loaded world before returning. Requires an
     * exclusive task. Cancellation or redirection to a different world fails without
     * moving the player. Never queues a move.
     */
    HybridStatus (*move_now)(HybridContext *ctx, HybridUuid player, const HybridLocation *to);
    /**
     * Since 1.19. Online players whose `VISIBLE_BY_DEFAULT` is off, before any
     * viewer-specific overrides. Collected in one call without world access.
     */
    HybridStatus (*hidden_by_default)(HybridPluginId plugin, const HybridListSink_Uuid *out);
    /**
     * Since 1.20. Non-blocking per-tick snapshot of an online player, readable from any
     * thread without waiting for its world. `status::NOT_FOUND` when offline.
     */
    HybridStatus (*snapshot)(HybridPluginId plugin, HybridUuid player, HybridPlayerSnapshot *out);
    /**
     * Since 1.20. `Players::snapshot` of every online player in one call, without
     * waiting for their worlds.
     */
    HybridStatus (*snapshots)(HybridPluginId plugin, const HybridListSink_PlayerSnapshot *out);
};

/**
 * Objectives, scores and teams of the main scoreboard. A holder is a player name or an
 * entity UUID as text. From any thread.
 */
/* Tier: common. */
#define HYBRID_SCOREBOARD_NAME "hybrid.scoreboard"
#define HYBRID_SCOREBOARD_MAJOR 1
#define HYBRID_SCOREBOARD_MINOR 1
struct HybridScoreboard {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds an objective: name, criterion (e.g. `dummy`), display name.
     * `status::INVALID_ARGUMENT` when it exists.
     */
    HybridStatus (*objective_add)(HybridPluginId plugin, HybridStr name, HybridStr criterion, HybridText display);
    /**
     * Removes an objective.
     */
    HybridStatus (*objective_remove)(HybridPluginId plugin, HybridStr name);
    /**
     * Shows an objective in a display slot (`display_slot`); an empty name clears it.
     */
    HybridStatus (*objective_display)(HybridPluginId plugin, uint32_t slot, HybridStr name);
    /**
     * A score of a holder in an objective; `status::NOT_FOUND` when it has none.
     */
    HybridStatus (*score)(HybridPluginId plugin, HybridStr objective, HybridStr holder, int32_t *out);
    /**
     * Sets a score.
     */
    HybridStatus (*score_set)(HybridPluginId plugin, HybridStr objective, HybridStr holder, int32_t value);
    /**
     * Resets a holder's score in an objective (empty: in all).
     */
    HybridStatus (*score_reset)(HybridPluginId plugin, HybridStr objective, HybridStr holder);
    /**
     * Adds a team.
     */
    HybridStatus (*team_add)(HybridPluginId plugin, HybridStr name);
    /**
     * Removes a team.
     */
    HybridStatus (*team_remove)(HybridPluginId plugin, HybridStr name);
    /**
     * Puts a holder into a team (leaving its old one).
     */
    HybridStatus (*team_join)(HybridPluginId plugin, HybridStr team, HybridStr holder);
    /**
     * Takes a holder out of its team.
     */
    HybridStatus (*team_leave)(HybridPluginId plugin, HybridStr holder);
    /**
     * Changes a team option (`team_option`): texts as JSON text or plain, the others
     * in their `/team modify` form.
     */
    HybridStatus (*team_set)(HybridPluginId plugin, HybridStr team, uint32_t option, HybridStr value);
    /**
     * The team of a holder; `status::NOT_FOUND` for none.
     */
    HybridStatus (*team_of)(HybridPluginId plugin, HybridStr holder, HybridStrBuf *out);
    /**
     * The teams' names in creation order.
     */
    HybridStatus (*teams)(HybridPluginId plugin, const HybridListSink_Str *out);
    /**
     * A team (one element); `status::NOT_FOUND` for an unknown team.
     */
    HybridStatus (*team)(HybridPluginId plugin, HybridStr name, const HybridListSink_TeamInfo *out);
    /**
     * Every objective. Since 1.1.
     */
    HybridStatus (*objectives)(HybridPluginId plugin, const HybridListSink_ObjectiveInfo *out);
    /**
     * Changes an objective's display name and `render_type`, as `/scoreboard
     * objectives modify`. Since 1.1.
     */
    HybridStatus (*objective_set)(HybridPluginId plugin, HybridStr name, HybridText display, uint32_t render_type);
    /**
     * Sets an objective's `number_format` with its value (JSON text). Since 1.1.
     */
    HybridStatus (*objective_set_format)(HybridPluginId plugin, HybridStr name, uint32_t format, HybridText value);
    /**
     * The scores of an objective. Since 1.1.
     */
    HybridStatus (*scores)(HybridPluginId plugin, HybridStr objective, const HybridListSink_ScoreInfo *out);
    /**
     * Every holder with a score. Since 1.1.
     */
    HybridStatus (*holders)(HybridPluginId plugin, const HybridListSink_Str *out);
    /**
     * Locks or unlocks a score (creating it), as `/scoreboard players enable`. Since 1.1.
     */
    HybridStatus (*score_set_locked)(HybridPluginId plugin, HybridStr objective, HybridStr holder, HybridBool locked);
    /**
     * Sets a score's display name (empty: none), creating it. Since 1.1.
     */
    HybridStatus (*score_set_display)(HybridPluginId plugin, HybridStr objective, HybridStr holder, HybridText display);
    /**
     * Sets a score's `number_format` with its value (JSON text). Since 1.1.
     */
    HybridStatus (*score_set_format)(HybridPluginId plugin, HybridStr objective, HybridStr holder, uint32_t format, HybridText value);
};

/**
 * Custom boss bars. A key is `namespace:path`; without a namespace the plugin's id. From
 * any thread.
 */
/* Tier: common. */
#define HYBRID_BOSS_BARS_NAME "hybrid.bossbars"
#define HYBRID_BOSS_BARS_MAJOR 1
#define HYBRID_BOSS_BARS_MINOR 1
struct HybridBossBars {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Creates a boss bar with a name.
     */
    HybridStatus (*create)(HybridPluginId plugin, HybridStr key, HybridText name);
    /**
     * Removes a boss bar.
     */
    HybridStatus (*remove)(HybridPluginId plugin, HybridStr key);
    /**
     * A boss bar's state.
     */
    HybridStatus (*get)(HybridPluginId plugin, HybridStr key, HybridBossBarState *out);
    /**
     * Changes a boss bar's state.
     */
    HybridStatus (*set)(HybridPluginId plugin, HybridStr key, const HybridBossBarState *state);
    /**
     * Renames a boss bar.
     */
    HybridStatus (*set_name)(HybridPluginId plugin, HybridStr key, HybridText name);
    /**
     * Shows (non-zero) or hides a boss bar for a player.
     */
    HybridStatus (*show)(HybridPluginId plugin, HybridStr key, HybridUuid player, HybridBool shown);
    /**
     * The keys of all custom boss bars (also those of `/bossbar` and of other plugins).
     */
    HybridStatus (*list)(HybridPluginId plugin, const HybridListSink_Str *out);
    /**
     * A boss bar with its name and players (one element); `status::NOT_FOUND` for an
     * unknown key.
     */
    HybridStatus (*info)(HybridPluginId plugin, HybridStr key, const HybridListSink_BossBarInfo *out);
    /**
     * Since 1.1. The boss bar of an entity (a wither's, the ender dragon's of its fight)
     * with its name and players (one element); `status::NOT_FOUND` for an entity
     * without one.
     */
    HybridStatus (*entity_bar)(HybridContext *ctx, HybridUuid entity, const HybridListSink_EntityBarInfo *out);
    /**
     * Since 1.1. Changes the boss bar of an entity. The game changes it on as Vanilla
     * does: the progress follows the entity's health, the players those near it.
     */
    HybridStatus (*set_entity_bar)(HybridContext *ctx, HybridUuid entity, const HybridEntityBarState *state);
    /**
     * Since 1.1. Renames the boss bar of an entity (until the entity is renamed).
     */
    HybridStatus (*set_entity_bar_name)(HybridContext *ctx, HybridUuid entity, HybridText name);
    /**
     * Since 1.1. Shows (non-zero) or hides the boss bar of an entity for a player.
     */
    HybridStatus (*show_entity_bar)(HybridContext *ctx, HybridUuid entity, HybridUuid player, HybridBool shown);
};

/**
 * The server as a whole.
 */
/* Tier: core. */
#define HYBRID_SERVER_NAME "hybrid.server"
#define HYBRID_SERVER_MAJOR 1
#define HYBRID_SERVER_MINOR 9
struct HybridServer {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Tick statistics and player counts.
     */
    HybridStatus (*stats)(HybridPluginId plugin, HybridServerStats *out);
    /**
     * Replaces the server list's message of the day.
     */
    HybridStatus (*set_motd)(HybridPluginId plugin, HybridText motd);
    /**
     * Sends a system message to every player and the log.
     */
    HybridStatus (*broadcast)(HybridPluginId plugin, HybridText message);
    /**
     * Adds an entry to an access list (non-zero `add`) or removes it.
     */
    HybridStatus (*access_set)(HybridPluginId plugin, const HybridAccessEntry *entry, HybridBool add);
    /**
     * Whether a player (or address) is on an access list (0 or 1).
     */
    HybridStatus (*access_get)(HybridPluginId plugin, uint32_t list, HybridUuid player, HybridStr name, HybridBool *out);
    /**
     * The players on an access list (not `IP_BAN` and `WHITELIST_ON`).
     */
    HybridStatus (*access_list)(HybridPluginId plugin, uint32_t list, const HybridListSink_Uuid *out);
    /**
     * Since 1.1. The state of `/tick`: `tick_flag` bits.
     */
    HybridStatus (*tick_state)(HybridPluginId plugin, uint32_t *out);
    /**
     * Since 1.1. Whether the plugin lets the empty server pause
     * (`pause-when-empty-seconds`, Paper's `allowPausing`): it pauses only while no plugin
     * forbids it. Every plugin allows it until it says otherwise.
     */
    HybridStatus (*set_pause_allowed)(HybridPluginId plugin, HybridBool allowed);
    /**
     * Since 1.1. Writes every online player's data file (`PlayerList.saveAll`, Bukkit's
     * `savePlayers`); the writes finish in the players' worlds' next phase.
     */
    HybridStatus (*save_players)(HybridPluginId plugin);
    /**
     * Since 1.1. Whether players who are not whitelisted are kicked when the whitelist
     * changes (`enforce-whitelist`).
     */
    HybridStatus (*whitelist_enforced)(HybridPluginId plugin, HybridBool *out);
    /**
     * Since 1.1. Sets `enforce-whitelist` until the server stops; turned on, players who
     * are not whitelisted are kicked at once while the whitelist is on.
     */
    HybridStatus (*set_whitelist_enforced)(HybridPluginId plugin, HybridBool enforced);
    /**
     * Since 1.1. The spawn protection radius in blocks (`spawn-protection`).
     */
    HybridStatus (*spawn_protection)(HybridPluginId plugin, int32_t *out);
    /**
     * Since 1.1. Sets the spawn protection radius (Bukkit's `setSpawnRadius`) until the
     * server stops; 0 turns it off. `status::INVALID_ARGUMENT` when negative.
     */
    HybridStatus (*set_spawn_protection)(HybridPluginId plugin, int32_t radius);
    /**
     * Since 1.1. The world players respawn in without a bed or anchor
     * (`MinecraftServer.findRespawnDimension`: the world of the respawn data when it is
     * loaded, else the overworld).
     */
    HybridStatus (*respawn_world)(HybridPluginId plugin, HybridWorldHandle *out);
    /**
     * Since 1.2. Always false: the server has no maintenance mode any more (a plugin
     * provides one, e.g. with `PLAYER_LOGIN`).
     */
    /* Tier: extension. */
    HybridStatus (*maintenance)(HybridPluginId plugin, HybridBool *out);
    /**
     * Since 1.2. Unsupported: the server has no maintenance mode any more (a plugin
     * provides one, e.g. with `PLAYER_LOGIN`).
     */
    /* Tier: extension. */
    HybridStatus (*set_maintenance)(HybridPluginId plugin, HybridBool on, HybridStr reason);
    /**
     * Since 1.2. Schedules a restart in `seconds` with a countdown for the players, as
     * `/hybrid restart`: the server saves and exits with `restart.exit-code`. Replaces
     * a scheduled one. Applies with the next tick (after `SERVER_RESTART_SCHEDULE`).
     */
    /* Tier: extension. */
    HybridStatus (*schedule_restart)(HybridPluginId plugin, uint32_t seconds, HybridStr reason);
    /**
     * Since 1.2. Cancels a scheduled restart; whether one was scheduled.
     */
    /* Tier: extension. */
    HybridStatus (*cancel_restart)(HybridPluginId plugin, HybridBool *out);
    /**
     * Since 1.2. Starts a backup of the worlds (`backup.*`), as `/hybrid backup now`;
     * `SERVER_BACKUP_FINISH` tells when it is written. Does nothing while one runs.
     */
    /* Tier: extension. */
    HybridStatus (*start_backup)(HybridPluginId plugin);
    /**
     * Since 1.2. Starts generating every chunk of the square of `2 * radius + 1` chunks
     * around chunk `center_x`, `center_z` of a world, as `/hybrid pregen`, in the
     * background without lag. `status::INVALID_ARGUMENT` for a radius below 1 or above
     * 1875000, `status::LIMIT` when the world has one running.
     */
    /* Tier: extension. */
    HybridStatus (*start_pregen)(HybridPluginId plugin, HybridWorldHandle world, int32_t center_x, int32_t center_z, int32_t radius);
    /**
     * Since 1.2. Cancels the chunk pregeneration of a world; whether one ran.
     */
    /* Tier: extension. */
    HybridStatus (*cancel_pregen)(HybridPluginId plugin, HybridWorldHandle world, HybridBool *out);
    /**
     * Since 1.3. The durations of the last 100 ticks in nanoseconds
     * (`MinecraftServer.tickTimesNanos`, Paper's `getTickTimes`): entry `tick % 100` is
     * that tick's, 0 for a tick that has not run yet.
     */
    HybridStatus (*tick_times)(HybridPluginId plugin, const HybridListSink_i64 *out);
    /**
     * Since 1.4. Sets how many players may be online (`max-players`, Bukkit's
     * `setMaxPlayers`) until the server stops; the server list shows it.
     * `status::INVALID_ARGUMENT` when negative.
     */
    HybridStatus (*set_max_players)(HybridPluginId plugin, int32_t max);
    /**
     * Since 1.4. Sets the seconds without players after which the server pauses
     * (`pause-when-empty-seconds`) until it stops; 0 or less never pauses.
     */
    HybridStatus (*set_pause_when_empty)(HybridPluginId plugin, int32_t seconds);
    /**
     * Since 1.4. Makes `world` the world players respawn in without a bed or anchor
     * (`Server::respawn_world`): the dimension of the respawn data, saved with it.
     */
    HybridStatus (*set_respawn_world)(HybridPluginId plugin, HybridWorldHandle world);
    /**
     * Since 1.4. Sends every player the recipes, tags and advancements anew
     * (Bukkit's `updateResources`).
     */
    HybridStatus (*update_resources)(HybridPluginId plugin);
    /**
     * Since 1.5. Takes the next network id of the server's entity id counter (the one
     * its entities get), for entities a plugin shows with its own packets.
     */
    HybridStatus (*next_entity_id)(HybridPluginId plugin, int32_t *out);
    /**
     * Since 1.5. The ticks `/tick step` still runs while the game is frozen
     * (`frozenTicksToRun`).
     */
    HybridStatus (*frozen_ticks_to_run)(HybridPluginId plugin, int32_t *out);
    /**
     * Since 1.8. The live `BAN` or `IP_BAN` list, one JSON object per entry in list file format.
     */
    HybridStatus (*ban_entries)(HybridPluginId plugin, uint32_t list, const HybridListSink_Str *out);
    /**
     * Since 1.8. The current idle timeout in minutes (zero disables it).
     */
    HybridStatus (*idle_timeout)(HybridPluginId plugin, int32_t *out);
    /**
     * Since 1.8. The level's default game mode id.
     */
    HybridStatus (*default_game_mode)(HybridPluginId plugin, int32_t *out);
    /**
     * Since 1.8. Starts a sprint of positive length and reports whether it interrupted one.
     */
    HybridStatus (*request_sprint)(HybridPluginId plugin, int32_t ticks, HybridBool *out);
    /**
     * Since 1.9. In an exclusive global callback, saves all online players including
     * statistics and advancements. Failure can mean a partial save.
     */
    HybridStatus (*save_players_now)(HybridContext *ctx);
};

/**
 * Entities on their owner.
 */
/* Tier: common. */
#define HYBRID_ENTITIES_NAME "hybrid.entities"
#define HYBRID_ENTITIES_MAJOR 1
#define HYBRID_ENTITIES_MINOR 20
struct HybridEntities {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Where the entity is.
     */
    HybridStatus (*location)(HybridContext *ctx, HybridUuid entity, HybridLocation *out);
    /**
     * Its type.
     */
    HybridStatus (*kind)(HybridContext *ctx, HybridUuid entity, HybridKey *out);
    /**
     * Teleports the entity; players may go to another world, other entities only within
     * theirs.
     */
    HybridStatus (*teleport)(HybridContext *ctx, HybridUuid entity, const HybridLocation *to);
    /**
     * Sets the entity's motion in blocks per tick (at most 10 per axis).
     */
    HybridStatus (*set_velocity)(HybridContext *ctx, HybridUuid entity, HybridVec3 velocity);
    /**
     * Spawns an entity as `/summon` does; writes its UUID.
     */
    HybridStatus (*spawn)(HybridContext *ctx, HybridWorldHandle world, const HybridSpawnSpec *spec, HybridUuid *out);
    /**
     * Removes an entity (not a player).
     */
    HybridStatus (*remove)(HybridContext *ctx, HybridUuid entity);
    /**
     * The entities within a radius of a position, nearest first, of one type
     * (`key::NONE`: any).
     */
    HybridStatus (*near)(HybridContext *ctx, HybridWorldHandle world, HybridVec3 center, double radius, HybridKey kind, const HybridListSink_Uuid *out);
    /**
     * The entities whose bounding box intersects a box (each side at most
     * `entity_limits::MAX_BOX_SIDE`), in the order of the world's entity sections, of
     * one type (`key::NONE`: any).
     */
    HybridStatus (*in_box)(HybridContext *ctx, HybridWorldHandle world, HybridAabb area, HybridKey kind, const HybridListSink_EntityInfo *out);
    /**
     * A property (`prop`).
     */
    HybridStatus (*get)(HybridContext *ctx, HybridUuid entity, uint32_t prop, HybridValue *out);
    /**
     * Changes a property (`prop`).
     */
    HybridStatus (*set)(HybridContext *ctx, HybridUuid entity, uint32_t prop, const HybridValue *value);
    /**
     * The custom name as JSON text; `status::NOT_FOUND` without one.
     */
    HybridStatus (*name)(HybridContext *ctx, HybridUuid entity, HybridStrBuf *out);
    /**
     * Sets the custom name; an empty text removes it.
     */
    HybridStatus (*set_name)(HybridContext *ctx, HybridUuid entity, HybridText name);
    /**
     * The passengers, first the controlling one.
     */
    HybridStatus (*passengers)(HybridContext *ctx, HybridUuid entity, const HybridListSink_Uuid *out);
    /**
     * The vehicle; `status::NOT_FOUND` when it rides nothing.
     */
    HybridStatus (*vehicle)(HybridContext *ctx, HybridUuid entity, HybridUuid *out);
    /**
     * Mounts the entity on a vehicle as `/ride mount` (it leaves its old vehicle); a
     * player may be the vehicle too.
     */
    HybridStatus (*mount)(HybridContext *ctx, HybridUuid entity, HybridUuid vehicle);
    /**
     * Dismounts the entity as `/ride dismount`.
     */
    HybridStatus (*dismount)(HybridContext *ctx, HybridUuid entity);
    /**
     * An attribute of a living entity, e.g. the key of `minecraft:movement_speed`.
     */
    HybridStatus (*attribute)(HybridContext *ctx, HybridUuid entity, HybridKey attribute, HybridAttributeValue *out);
    /**
     * Sets an attribute's base value as `/attribute ... base set`.
     */
    HybridStatus (*set_attribute_base)(HybridContext *ctx, HybridUuid entity, HybridKey attribute, double base);
    /**
     * The modifiers of an attribute, its own then those of a player's equipment.
     */
    HybridStatus (*modifiers)(HybridContext *ctx, HybridUuid entity, HybridKey attribute, const HybridListSink_AttributeModifier *out);
    /**
     * Adds an attribute modifier as `/attribute ... modifier add`.
     */
    HybridStatus (*add_modifier)(HybridContext *ctx, HybridUuid entity, HybridKey attribute, const HybridAttributeModifier *modifier);
    /**
     * Removes an attribute modifier by its id.
     */
    HybridStatus (*remove_modifier)(HybridContext *ctx, HybridUuid entity, HybridKey attribute, HybridStr id);
    /**
     * Gives a living entity an effect.
     */
    HybridStatus (*add_effect)(HybridContext *ctx, HybridUuid entity, const HybridEffectSpec *effect);
    /**
     * Removes an effect (`key::NONE`: all).
     */
    HybridStatus (*remove_effect)(HybridContext *ctx, HybridUuid entity, HybridKey effect);
    /**
     * The entity's data as `/data get entity` shows it, as SNBT.
     */
    HybridStatus (*nbt)(HybridContext *ctx, HybridUuid entity, HybridStrBuf *out);
    /**
     * Merges SNBT into the entity's data as `/data merge entity` (not players).
     */
    HybridStatus (*merge_nbt)(HybridContext *ctx, HybridUuid entity, HybridStr snbt);
    /**
     * A persistent data value (one element); `status::NOT_FOUND` when there is none.
     * Keys are `namespace:path`; without a namespace the plugin's id. Saved with the
     * entity.
     */
    HybridStatus (*data)(HybridContext *ctx, HybridUuid entity, HybridStr key, const HybridListSink_DataValue *out);
    /**
     * Sets a persistent data value (at most `data_limits::MAX_VALUE` bytes and
     * `data_limits::MAX_KEYS` keys).
     */
    HybridStatus (*set_data)(HybridContext *ctx, HybridUuid entity, HybridStr key, const HybridDataValue *value);
    /**
     * Removes a persistent data value; OK when there is none.
     */
    HybridStatus (*remove_data)(HybridContext *ctx, HybridUuid entity, HybridStr key);
    /**
     * The persistent data keys.
     */
    HybridStatus (*data_keys)(HybridContext *ctx, HybridUuid entity, const HybridListSink_Str *out);
    /**
     * The players the entity is shown to.
     */
    HybridStatus (*viewers)(HybridContext *ctx, HybridUuid entity, const HybridListSink_Uuid *out);
    /**
     * Since 1.1. Gives a living entity an attribute its type does not have
     * (`Attributable.registerAttribute`) at the attribute's default; writes true, also
     * when it has the attribute already. `status::INVALID_ARGUMENT` for a key that is no
     * attribute.
     */
    HybridStatus (*register_attribute)(HybridContext *ctx, HybridUuid entity, HybridKey attribute, HybridBool *out);
    /**
     * Since 1.2. The entity does an action (`entity_action`); writes what the action
     * says. `status::INVALID_ARGUMENT` for an entity the action is not for.
     */
    HybridStatus (*act)(HybridContext *ctx, HybridUuid entity, const HybridActionSpec *spec, HybridValue *out);
    /**
     * Since 1.3. Hurts the entity as `hurtServer` (Bukkit's `Damageable.damage`): armour,
     * effects, invulnerability and the hurt events as for any damage. Writes whether it
     * was hurt. The causing and direct entities must be in the same world.
     */
    HybridStatus (*damage)(HybridContext *ctx, HybridUuid entity, float amount, const HybridDamageSpec *source, HybridBool *out);
    /**
     * Since 1.11. An action that writes a text (the `entity_action`s marked "for
     * `act_text`"); `status::INVALID_ARGUMENT` for an entity the action is not for.
     */
    HybridStatus (*act_text)(HybridContext *ctx, HybridUuid entity, const HybridActionSpec *spec, HybridStrBuf *out);
    /**
     * Since 1.15. `AttributeMap.getInstance` (Paper's `getAttribute`): creates the living
     * entity's instance of an attribute its type has at its current base, if it has none;
     * from then on the entity's saved data lists it (`attributes`). No events, nothing
     * sent. `status::NOT_FOUND` for an attribute the type does not have.
     */
    HybridStatus (*touch_attribute)(HybridContext *ctx, HybridUuid entity, HybridKey attribute);
    /**
     * Since 1.16. The entity's motion in blocks per tick (`getDeltaMovement`, saved as
     * `Motion`), without reading its whole data.
     */
    HybridStatus (*velocity)(HybridContext *ctx, HybridUuid entity, HybridVec3 *out);
    /**
     * Since 1.17. Several properties of the entity in one call: `out[i]` is what `get`
     * answers for `props[i]`, a value tagged `value_tag::NONE` where the entity has no
     * such property. `out` holds as many entries as `props`.
     * `status::NOT_FOUND` when the entity is gone.
     */
    HybridStatus (*get_many)(HybridContext *ctx, HybridUuid entity, HybridItems_u32 props, HybridItemsMut_Value out);
    /**
     * Since 1.17. `nbt` as binary NBT (an uncompressed compound with an empty name),
     * without formatting text.
     */
    HybridStatus (*nbt_bytes)(HybridContext *ctx, HybridUuid entity, const HybridByteSink *out);
    /**
     * Since 1.17. `merge_nbt` from binary NBT (an uncompressed compound with an empty
     * name).
     */
    HybridStatus (*merge_nbt_bytes)(HybridContext *ctx, HybridUuid entity, HybridBytes nbt);
    /**
     * Since 1.19. Drops count items from a player's inventory slot (0 through 42) as
     * one item entity. The slot must still match expected and the item in the spawn
     * data must match the requested part. A refused spawn leaves the slot unchanged.
     */
    HybridStatus (*drop_slot)(HybridContext *ctx, HybridUuid player, uint32_t slot, HybridItemStack expected, uint32_t count, const HybridSpawnSpec *spec, HybridUuid *out);
    /**
     * Since 1.20. Finalize a mob outside the world. The caller owns the returned
     * handle until `spawn_prepared` or `discard_prepared`. No spawn event yet.
     */
    HybridStatus (*prepare_mob)(HybridContext *ctx, HybridWorldHandle world, HybridKey kind, HybridVec3 pos, uint64_t *out);
    /**
     * Since 1.20. Consume the prepared mob before firing the spawn event. The spec
     * must name the same kind and a UUID, and may supply additional data but no passengers.
     */
    HybridStatus (*spawn_prepared)(HybridContext *ctx, HybridWorldHandle world, uint64_t draft, const HybridSpawnSpec *spec, HybridUuid *out);
    /**
     * Since 1.20. Forget an unspawned mob.
     */
    HybridStatus (*discard_prepared)(HybridPluginId plugin, uint64_t draft);
    /**
     * Since 1.20. Read `HEALTH`, `MAX_HEALTH`, `INVISIBLE`, `PERSISTENT` or `SAVED` (flags as zero or one).
     */
    HybridStatus (*prepared_property)(HybridPluginId plugin, uint64_t draft, uint32_t prop, double *out);
    /**
     * Since 1.20. Set HEALTH, INVISIBLE, PERSISTENT or SAVED.
     */
    HybridStatus (*set_prepared_property)(HybridPluginId plugin, uint64_t draft, uint32_t prop, double value);
    /**
     * Since 1.20. The base and effective value of an attribute of the mob.
     */
    HybridStatus (*prepared_attribute)(HybridPluginId plugin, uint64_t draft, HybridKey attribute, HybridAttributeValue *out);
    /**
     * Since 1.20. Set the base of an attribute the mob has.
     */
    HybridStatus (*set_prepared_base)(HybridPluginId plugin, uint64_t draft, HybridKey attribute, double base);
    /**
     * Since 1.20. Copy a slot (main hand, off hand, feet, legs, chest, head, body, saddle).
     */
    HybridStatus (*prepared_slot)(HybridPluginId plugin, uint64_t draft, uint32_t slot, HybridItemStack *out);
    /**
     * Since 1.20. Replace a slot with a copy of the stack, or EMPTY to clear it.
     */
    HybridStatus (*set_prepared_slot)(HybridPluginId plugin, uint64_t draft, uint32_t slot, HybridItemStack stack);
    /**
     * Since 1.20. Prepared fields as an SNBT compound for an entity snapshot.
     */
    HybridStatus (*prepared_data)(HybridPluginId plugin, uint64_t draft, HybridStrBuf *out);
};

/**
 * Mobs' AI and NPCs.
 */
/* Tier: common. */
#define HYBRID_AI_NAME "hybrid.ai"
#define HYBRID_AI_MAJOR 1
#define HYBRID_AI_MINOR 1
struct HybridAi {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The mob's target; `status::NOT_FOUND` for none.
     */
    HybridStatus (*target)(HybridContext *ctx, HybridUuid mob, HybridUuid *out);
    /**
     * Sets the mob's target (`Uuid::NIL` forgets it), with the target event.
     */
    HybridStatus (*set_target)(HybridContext *ctx, HybridUuid mob, HybridUuid target);
    /**
     * Lets the mob walk to a position with a speed modifier (1 normal) by its own path
     * finding; a speed of 0 or less stops it. `status::NOT_FOUND` when no path is found.
     */
    HybridStatus (*navigate)(HybridContext *ctx, HybridUuid mob, HybridVec3 to, double speed);
    /**
     * Makes the mob walk straight towards a point at a speed modifier, for one AI tick,
     * without path finding; a plugin that finds its own paths calls it every tick.
     */
    HybridStatus (*move_to)(HybridContext *ctx, HybridUuid mob, HybridVec3 to, double speed);
    /**
     * The mob's melee attack on an entity (`Mob.doHurtTarget`: its attack damage with its
     * weapon, knockback and enchantments, the attack event), with the swing of its arm;
     * writes whether it hit.
     */
    HybridStatus (*attack)(HybridContext *ctx, HybridUuid mob, HybridUuid target, HybridBool *out);
    /**
     * Adds a plugin goal to the mob; writes its id. Mobs without plugin goals keep
     * Vanilla's goals and random sequence unchanged.
     */
    HybridStatus (*add_goal)(HybridContext *ctx, HybridUuid mob, const HybridGoalSpec *goal, uint64_t *out);
    /**
     * Removes a plugin goal; its `drop` runs.
     */
    HybridStatus (*remove_goal)(HybridContext *ctx, HybridUuid mob, uint64_t goal);
    /**
     * Removes the mob's Vanilla goals (`goal_clear` bits).
     */
    HybridStatus (*clear_goals)(HybridContext *ctx, HybridUuid mob, uint32_t which);
    /**
     * Spawns an NPC and writes its UUID: a mob, or a player NPC that clients see as a
     * player with the spec's profile and tab list entry. It moves with the server's
     * physics; `navigate`, `move_to`, `attack` and entity properties control it. It is
     * never saved and never despawns. `status::INVALID_ARGUMENT` for an unknown or
     * non-living type, a bad name or properties, a UUID in use.
     */
    HybridStatus (*spawn_npc)(HybridContext *ctx, HybridWorldHandle world, const HybridNpcSpec *spec, HybridUuid *out);
    /**
     * Changes a player NPC's profile (name and properties as in `NpcSpec`); its viewers
     * get the player again.
     */
    HybridStatus (*set_npc_profile)(HybridContext *ctx, HybridUuid npc, HybridStr name, HybridStr properties);
    /**
     * Since 1.1. Adds a plugin goal whose functions get a context (`ContextGoalSpec`);
     * writes its id. `remove_goal` removes it.
     */
    HybridStatus (*add_context_goal)(HybridContext *ctx, HybridUuid mob, const HybridContextGoalSpec *goal, uint64_t *out);
    /**
     * Since 1.1. The mob's goals (`MobGoals.getAllGoals`): the goal selector's, then the
     * target selector's, each with its Vanilla goals before its plugin goals.
     * `status::UNSUPPORTED` for brain mobs (villagers, piglins, ...), which act through
     * their brain.
     */
    HybridStatus (*goals)(HybridContext *ctx, HybridUuid mob, const HybridListSink_GoalInfo *out);
    /**
     * Since 1.1. Removes the mob's Vanilla goals with a key from both selectors
     * (`MobGoals.removeGoal(mob, key)`), with its next AI tick (a running one stops then).
     * `status::NOT_FOUND` when it has none with that key.
     */
    HybridStatus (*remove_vanilla_goals)(HybridContext *ctx, HybridUuid mob, HybridKey key);
    /**
     * Since 1.1. Finds a path of the mob to a position with its own navigation
     * (`Pathfinder.findPath(location, radius)`: `createPath` with `reach` as its reach
     * range, 0 to 256) without following it; writes its points. `status::NOT_FOUND` when
     * there is none.
     */
    HybridStatus (*find_path)(HybridContext *ctx, HybridUuid mob, HybridVec3 to, int32_t reach, const HybridListSink_PathPoint *out);
    /**
     * Since 1.1. The path the mob follows (`Pathfinder.getCurrentPath`);
     * `status::NOT_FOUND` when it follows none.
     */
    HybridStatus (*path)(HybridContext *ctx, HybridUuid mob, const HybridListSink_PathPoint *out);
    /**
     * Since 1.1. Bits of `nav_flag` of the mob's navigation.
     */
    HybridStatus (*nav_flags)(HybridContext *ctx, HybridUuid mob, uint32_t *out);
    /**
     * Since 1.1. Sets the bits of `nav_flag` of the mob's navigation.
     */
    HybridStatus (*set_nav_flags)(HybridContext *ctx, HybridUuid mob, uint32_t flags);
    /**
     * Since 1.1. Turns the mob's head towards a point through its look control
     * (`Mob.lookAt(x, y, z, headRotationSpeed, maxHeadPitch)`), for its next tick. A
     * negative speed or pitch takes the mob's own (`getHeadRotSpeed`, `getMaxHeadXRot`).
     */
    HybridStatus (*look_at)(HybridContext *ctx, HybridUuid mob, HybridVec3 at, float yaw_speed, float pitch_max);
};

/**
 * The worlds.
 */
/* Tier: core. */
#define HYBRID_WORLDS_NAME "hybrid.worlds"
#define HYBRID_WORLDS_MAJOR 1
#define HYBRID_WORLDS_MINOR 19
struct HybridWorlds {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The worlds, loaded or not, in index order.
     */
    HybridStatus (*list)(HybridPluginId plugin, const HybridListSink_WorldHandle *out);
    /**
     * What a world is (one element).
     */
    HybridStatus (*info)(HybridPluginId plugin, HybridWorldHandle world, const HybridListSink_WorldInfo *out);
    /**
     * The world of a dimension key or folder name; `status::NOT_FOUND` for none.
     */
    HybridStatus (*find)(HybridPluginId plugin, HybridStr name, HybridWorldHandle *out);
    /**
     * Creates an extra world, or loads it when its folder holds one (which keeps its seed
     * and generator), and writes its handle. It loads in the next global phase (the event
     * `WORLD_LOAD`); until then it is not usable.
     */
    HybridStatus (*create)(HybridPluginId plugin, const HybridWorldCreate *spec, HybridWorldHandle *out);
    /**
     * `create` that opens the world before it returns: an exclusive context can use it at
     * once. Its `WORLD_LOAD` follows in the next global phase.
     */
    HybridStatus (*open)(HybridContext *ctx, const HybridWorldCreate *spec, HybridWorldHandle *out);
    /**
     * Unloads an extra world in the next global phase, its chunks saved when `save` is
     * non-zero. `status::DENIED` for the default world's dimensions,
     * `status::INVALID_ARGUMENT` while players are in it.
     */
    HybridStatus (*unload)(HybridPluginId plugin, HybridWorldHandle world, HybridBool save);
    /**
     * The time of day in ticks (`/time query daytime` without the modulo).
     */
    HybridStatus (*time)(HybridPluginId plugin, HybridWorldHandle world, int64_t *out);
    /**
     * Sets the time of day (`/time set`).
     */
    HybridStatus (*set_time)(HybridPluginId plugin, HybridWorldHandle world, int64_t time);
    /**
     * The weather. The weather is the server's (Vanilla keeps one for all dimensions), so
     * every world reports the same.
     */
    HybridStatus (*weather)(HybridPluginId plugin, HybridWorldHandle world, HybridWeatherInfo *out);
    /**
     * Sets the weather (`weather`) for a duration in ticks (-1: Vanilla's random
     * duration), as `/weather`.
     */
    HybridStatus (*set_weather)(HybridPluginId plugin, HybridWorldHandle world, uint32_t weather, int32_t duration_ticks);
    /**
     * A game rule's value as `/gamerule` shows it, by its name (e.g. `keep_inventory`).
     */
    HybridStatus (*game_rule)(HybridPluginId plugin, HybridWorldHandle world, HybridStr rule, HybridStrBuf *out);
    /**
     * Sets a game rule (`true`, `false` or a number).
     */
    HybridStatus (*set_game_rule)(HybridPluginId plugin, HybridWorldHandle world, HybridStr rule, HybridStr value);
    /**
     * The world's spawn: where players without a respawn point appear in it.
     */
    HybridStatus (*spawn)(HybridContext *ctx, HybridWorldHandle world, HybridLocation *out);
    /**
     * Sets the world's spawn (`to.world` is ignored), as `/setworldspawn` there.
     */
    HybridStatus (*set_spawn)(HybridContext *ctx, HybridWorldHandle world, const HybridLocation *to);
    /**
     * The world border.
     */
    HybridStatus (*border)(HybridContext *ctx, HybridWorldHandle world, HybridBorderInfo *out);
    /**
     * Changes the world border as `/worldborder` (clients are told).
     */
    HybridStatus (*set_border)(HybridContext *ctx, HybridWorldHandle world, const HybridBorderInfo *border);
    /**
     * An explosion as TNT makes it.
     */
    HybridStatus (*explode)(HybridContext *ctx, HybridWorldHandle world, const HybridExplosionSpec *spec);
    /**
     * Traces a ray and writes the nearest hit (`kind` `ray_hit::MISS` for none).
     */
    HybridStatus (*raytrace)(HybridContext *ctx, HybridWorldHandle world, const HybridRaySpec *ray, HybridRayHit *out);
    /**
     * The collision boxes of the blocks that intersect `area`, as entities collide with
     * them (Vanilla's `getBlockCollisions`; flags from `collide_flag`: the world
     * border's too, cut to the area). Chunks that are not loaded have none.
     * `status::INVALID_ARGUMENT` for a side longer than `query_limits::MAX_EXTENT`.
     */
    HybridStatus (*collision_boxes)(HybridContext *ctx, HybridWorldHandle world, HybridAabb area, uint32_t flags, const HybridListSink_Aabb *out);
    /**
     * What a box overlaps (`box_hit` bits; flags from `collide_flag`).
     */
    HybridStatus (*box_check)(HybridContext *ctx, HybridWorldHandle world, HybridAabb area, uint32_t flags, uint32_t *out);
    /**
     * Collides a movement of a box as Vanilla's `Entity.collide` does (blocks, the world
     * border, the step up), the same physics the server's own movement check uses.
     */
    HybridStatus (*collide_move)(HybridContext *ctx, HybridWorldHandle world, const HybridMoveQuery *query, HybridMoveResult *out);
    /**
     * Since 1.1. Strikes a lightning bolt at `pos` (`flags` from `lightning_flag`); writes
     * the bolt's UUID.
     */
    HybridStatus (*strike_lightning)(HybridContext *ctx, HybridWorldHandle world, HybridVec3 pos, uint32_t flags, HybridUuid *out);
    /**
     * Since 1.2. The game time (`Level.getGameTime`): ticks the world has run, which
     * `set_time` does not change.
     */
    HybridStatus (*game_time)(HybridContext *ctx, HybridWorldHandle world, int64_t *out);
    /**
     * Since 1.2. How much this tick darkens the sky light (`skyDarken`, 0 to 11: the time
     * of day and the weather).
     */
    HybridStatus (*sky_darken)(HybridContext *ctx, HybridWorldHandle world, int32_t *out);
    /**
     * Since 1.3. The world's view distance in chunks (`World.getViewDistance`): its
     * configured one or the last a plugin set; memory pressure
     * (`performance.overload.memory-percent`) may send less for a while.
     * `status::NOT_FOUND` for a world that is not loaded.
     */
    HybridStatus (*view_distance)(HybridPluginId plugin, HybridWorldHandle world, int32_t *out);
    /**
     * Since 1.3. Sets the world's view distance in chunks, `distance_limits::MIN` to
     * `distance_limits::MAX` (`World.setViewDistance`): the players' chunks follow in
     * the world's next tick and their clients learn it. `status::INVALID_ARGUMENT`
     * outside the limits, `status::NOT_FOUND` for a world that is not loaded.
     */
    HybridStatus (*set_view_distance)(HybridPluginId plugin, HybridWorldHandle world, int32_t distance);
    /**
     * Since 1.3. The world's simulation distance in chunks (`World.getSimulationDistance`):
     * its configured one or the last a plugin set; the overload regulator
     * (`performance.overload`) may tick less for a while. `status::NOT_FOUND` for a
     * world that is not loaded.
     */
    HybridStatus (*simulation_distance)(HybridPluginId plugin, HybridWorldHandle world, int32_t *out);
    /**
     * Since 1.3. Sets the world's simulation distance in chunks, `distance_limits::MIN`
     * to `distance_limits::MAX` (`World.setSimulationDistance`), in the world's next
     * tick. `status::INVALID_ARGUMENT` outside the limits, `status::NOT_FOUND` for a
     * world that is not loaded.
     */
    HybridStatus (*set_simulation_distance)(HybridPluginId plugin, HybridWorldHandle world, int32_t distance);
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
    HybridStatus (*place_feature)(HybridContext *ctx, HybridWorldHandle world, const HybridFeatureSpec *spec, const HybridListSink_FeatureBlock *out);
    /**
     * Since 1.5. The mob cap of a `spawn_category` in a world (Bukkit's
     * `getSpawnLimit`): a plugin's, else the configured one.
     */
    HybridStatus (*spawn_limit)(HybridContext *ctx, HybridWorldHandle world, uint32_t category, int32_t *out);
    /**
     * Since 1.5. Sets the mob cap of a `spawn_category` (Bukkit's `setSpawnLimit`, not
     * saved); a negative limit goes back to the configured one.
     */
    HybridStatus (*set_spawn_limit)(HybridContext *ctx, HybridWorldHandle world, uint32_t category, int32_t limit);
    /**
     * Since 1.5. Ticks between the natural spawn rounds of a `spawn_category` (Bukkit's
     * `getTicksPerSpawns`): a plugin's, else the configured interval; 0 when a plugin
     * turned the category off.
     */
    HybridStatus (*ticks_per_spawn)(HybridContext *ctx, HybridWorldHandle world, uint32_t category, int32_t *out);
    /**
     * Since 1.5. Sets the ticks between natural spawn rounds of a `spawn_category`
     * (Bukkit's `setTicksPerSpawns`, not saved): 0 spawns none of it, a negative value
     * goes back to the configured interval.
     */
    HybridStatus (*set_ticks_per_spawn)(HybridContext *ctx, HybridWorldHandle world, uint32_t category, int32_t ticks);
    /**
     * Since 1.5. The `spawn_flag` bits of what natural spawning spawns in a world.
     */
    HybridStatus (*spawn_flags)(HybridContext *ctx, HybridWorldHandle world, uint32_t *out);
    /**
     * Since 1.5. Sets what natural spawning spawns (Bukkit's `setSpawnFlags`, not saved);
     * the difficulty and the game rules still apply.
     */
    HybridStatus (*set_spawn_flags)(HybridContext *ctx, HybridWorldHandle world, uint32_t flags);
    /**
     * Since 1.5. Whether the world's generation settings ask for a bonus chest
     * (`world_gen_settings.dat`'s `bonus_chest`).
     */
    HybridStatus (*bonus_chest)(HybridContext *ctx, HybridWorldHandle world, HybridBool *out);
    /**
     * Since 1.5. A game event at `pos` (`Level.gameEvent`: vibrations, sculk, wardens),
     * caused by the entity `source` of this world (`Uuid::NIL`: none).
     * `status::NOT_FOUND` for an unknown event (`minecraft:game_event`).
     */
    HybridStatus (*game_event)(HybridContext *ctx, HybridWorldHandle world, HybridKey event, HybridVec3 pos, HybridUuid source);
    /**
     * Since 1.5. The nearest structure of `structure` (a structure id or `#tag`) within
     * `radius` chunks of `from`, as `/locate structure` finds it; `skip_known` skips
     * structures found before and marks the one found (an explorer map's search).
     * `status::NOT_FOUND` when there is none, the world generates no structures or the
     * structure is unknown. Since 1.15 `structure` may name several, separated by spaces:
     * one search for all of them (one `STRUCTURES_LOCATE` event).
     */
    HybridStatus (*locate_structure)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos from, HybridStr structure, int32_t radius, HybridBool skip_known, HybridStructureHit *out);
    /**
     * Since 1.5. The state of the world's dragon fight; `status::NOT_FOUND` in a world
     * without one.
     */
    HybridStatus (*dragon_fight)(HybridContext *ctx, HybridWorldHandle world, HybridDragonFightInfo *out);
    /**
     * Since 1.5. An action of the world's dragon fight (`dragon_fight_action`);
     * `status::NOT_FOUND` in a world without one.
     */
    HybridStatus (*dragon_fight_act)(HybridContext *ctx, HybridWorldHandle world, uint32_t action, int64_t arg, HybridBool *out);
    /**
     * Since 1.6. The nearest of the biomes of `search` around its start, as `/locate biome`
     * finds it (`BiomeSource.findClosestBiome3d`; Paper's `locateNearestBiome`).
     * `status::NOT_FOUND` when there is none in reach or the world has no generator;
     * `status::INVALID_ARGUMENT` for a start beyond the world's 30 million blocks.
     */
    HybridStatus (*locate_biome)(HybridContext *ctx, HybridWorldHandle world, const HybridBiomeSearch *search, HybridBiomeHit *out);
    /**
     * Since 1.8. A property of the world (`world_prop`).
     */
    HybridStatus (*prop)(HybridContext *ctx, HybridWorldHandle world, uint32_t prop, HybridValue *out);
    /**
     * Since 1.8. Sets a property of the world (`world_prop`).
     */
    HybridStatus (*set_prop)(HybridContext *ctx, HybridWorldHandle world, uint32_t prop, const HybridValue *value);
    /**
     * Since 1.8. Where lightning near `pos` strikes (`findLightningTargetAround`: a
     * lightning rod in reach, else a living entity under the open sky in reach, else the
     * top of the column), a `value_tag::VEC3` block position; with `rod_only` only a
     * rod, none without one. Uses the world's random.
     */
    HybridStatus (*lightning_target)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBool rod_only, HybridValue *out);
    /**
     * Since 1.8. The plugin data of the world or of the loaded chunk `x`, `z`
     * (`data_scope`): uncompressed NBT with a named root compound, empty without any.
     * `status::NOT_FOUND` for a chunk that is not loaded.
     */
    HybridStatus (*plugin_data)(HybridContext *ctx, HybridWorldHandle world, uint32_t scope, int32_t x, int32_t z, const HybridByteSink *out);
    /**
     * Since 1.8. Replaces that plugin data (an empty compound removes it); saved with the
     * world or the chunk. A chunk's also inside the in-tick events whose world lends its
     * level (block change and fluid flow events included, see the crate docs); the
     * world's there answers `status::WRONG_OWNER`.
     */
    HybridStatus (*set_plugin_data)(HybridContext *ctx, HybridWorldHandle world, uint32_t scope, int32_t x, int32_t z, HybridBytes nbt);
    /**
     * Since 1.8. Where a player with the respawn point `at` (its block position, yaw and
     * pitch; `forced` as `/spawnpoint` sets it) respawns in this world
     * (`findRespawnAndUseSpawnBlock` without using an anchor charge): beside a usable bed
     * or charged anchor, or on a free forced position. `status::NOT_FOUND` when the
     * bed or anchor is gone or the forced position is blocked. Loads the chunks there.
     */
    HybridStatus (*respawn_position)(HybridContext *ctx, HybridWorldHandle world, const HybridLocation *at, HybridBool forced, HybridLocation *out);
    /**
     * Since 1.10. The points of interest within `radius` blocks of `center` (at most
     * `query_limits::MAX_POI_RADIUS`; a square of loaded POI sections, then the
     * distance) that `occupancy` (`poi_occupancy`) accepts, nearest first. Only loaded
     * chunks are searched; no chunk is loaded.
     */
    HybridStatus (*poi)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos center, int32_t radius, uint32_t occupancy, const HybridListSink_PoiHit *out);
    /**
     * Since 1.10. A world clock (`minecraft:world_clock`) as the world sees it;
     * `status::NOT_FOUND` for an unknown clock.
     */
    HybridStatus (*clock)(HybridContext *ctx, HybridWorldHandle world, HybridKey clock, HybridClockInfo *out);
    /**
     * Since 1.10. Sets a world clock's ticks, rate (above 0) and pause as `/time` does;
     * the players get the clock anew. `status::NOT_FOUND` for an unknown clock,
     * `status::INVALID_ARGUMENT` for a rate of 0 or less.
     */
    HybridStatus (*set_clock)(HybridContext *ctx, HybridWorldHandle world, HybridKey clock, const HybridClockInfo *info);
    /**
     * Since 1.10. Whether a naturally generated `structure` (`minecraft:worldgen/structure`)
     * covers `pos` (`StructureManager.getStructureWithPieceAt`: inside one of its
     * pieces), from the structure starts of the loaded chunks (no chunk is loaded or
     * generated); `status::NOT_LOADED` when the chunk at `pos` is not loaded,
     * `status::NOT_FOUND` for an unknown structure.
     */
    HybridStatus (*structure_at)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridStr structure, HybridBool *out);
    /**
     * Since 1.17. Shows particles to the players of the world `to` selects, in one call
     * from any thread (Bukkit's `World.spawnParticle`); where players are comes from what
     * the world published at the end of its last tick (`players.positions`).
     */
    HybridStatus (*particles)(HybridPluginId plugin, HybridWorldHandle world, const HybridParticleSpec *particles, const HybridBroadcast *to);
    /**
     * Since 1.17. Plays a sound to the players of the world `to` selects, in one call from
     * any thread (Bukkit's `World.playSound`), placed as `players.positions` publishes
     * them.
     */
    HybridStatus (*play_sound)(HybridPluginId plugin, HybridWorldHandle world, const HybridSoundSpec *sound, const HybridBroadcast *to);
    /**
     * Since 1.18. Plans a seeded feature on a generator's 3 by 3 chunk area, without
     * touching the live world. `min` is the lowest block corner. `states` contains the
     * numeric block states in generator order (X fastest, then Z, then Y). Returns
     * each position once with its final state, or no blocks if placement failed.
     */
    HybridStatus (*plan_feature)(HybridPluginId plugin, const HybridFeatureSpec *spec, HybridBlockPos min, HybridItems_u32 states, const HybridListSink_FeatureBlock *out);
    /**
     * Since 1.19. Exclusive global callbacks only. Saves this generation without players.
     * Without flush, success confirms acceptance. With flush, it confirms the writes.
     */
    HybridStatus (*save_now)(HybridContext *ctx, HybridWorldHandle world, HybridBool flush);
    /**
     * Since 1.19. Removes this extra world during an exclusive global callback.
     * With save, all writes must succeed first. Failure leaves the world loaded.
     */
    HybridStatus (*unload_now)(HybridContext *ctx, HybridWorldHandle world, HybridBool save);
};

/**
 * Blocks on their owner. States are numeric (`BlockState`); `parse_state` and
 * `state_text` convert them from and to text. Block arrays over a `BlockBox` are indexed
 * `((y - min.y) * size_z + (z - min.z)) * size_x + (x - min.x)`.
 */
/* Tier: common. */
#define HYBRID_BLOCKS_NAME "hybrid.blocks"
#define HYBRID_BLOCKS_MAJOR 1
#define HYBRID_BLOCKS_MINOR 12
struct HybridBlocks {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The state of a text (`minecraft:stone`, `minecraft:oak_log[axis=x]`).
     */
    HybridStatus (*parse_state)(HybridPluginId plugin, HybridStr text, HybridBlockState *out);
    /**
     * The text of a state, e.g. `minecraft:oak_log[axis=y]`.
     */
    HybridStatus (*state_text)(HybridPluginId plugin, HybridBlockState state, HybridStrBuf *out);
    /**
     * The block type of a state.
     */
    HybridStatus (*state_type)(HybridPluginId plugin, HybridBlockState state, HybridKey *out);
    /**
     * The state at a position; `status::NOT_LOADED` outside loaded chunks.
     */
    HybridStatus (*get)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBlockState *out);
    /**
     * Sets a state (`mode` from `set_mode`); writes whether the block changed.
     */
    HybridStatus (*set)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBlockState state, uint32_t mode, HybridBool *out);
    /**
     * The states of a box into `out` (its volume, at most
     * `block_limits::MAX_BOX_VOLUME`); `block_state::NONE` outside loaded chunks.
     */
    HybridStatus (*get_box)(HybridContext *ctx, HybridWorldHandle world, HybridBlockBox area, HybridItemsMut_BlockState out);
    /**
     * Sets the states of a box (its volume, in array order); entries of
     * `block_state::NONE` and positions outside loaded chunks are skipped. Writes how
     * many blocks changed.
     */
    HybridStatus (*set_box)(HybridContext *ctx, HybridWorldHandle world, HybridBlockBox area, HybridItems_BlockState states, uint32_t mode, uint64_t *out);
    /**
     * The block entity as `/data get block` shows it, as SNBT; `status::NOT_FOUND`
     * without one.
     */
    HybridStatus (*entity_nbt)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridStrBuf *out);
    /**
     * Merges SNBT into a block entity as `/data merge block`; persistent data
     * (`PublicBukkitValues`) and other servers' keys replace the old value instead (an
     * empty compound removes it). Since 1.5 a beacon reads Paper's `Paper.Range` (its
     * effect range in blocks; negative: Vanilla's) and a beehive Paper's
     * `Bukkit.MaxEntities` (how many bees it holds, 3 in Vanilla) from these keys.
     */
    HybridStatus (*merge_entity_nbt)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridStr snbt);
    /**
     * The biome at a position.
     */
    HybridStatus (*biome)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridKey *out);
    /**
     * Sets the biome of a box as `/fillbiome` (loaded chunks; clients get the chunks
     * again).
     */
    HybridStatus (*set_biome)(HybridContext *ctx, HybridWorldHandle world, HybridBlockBox area, HybridKey biome);
    /**
     * The sky and block light at a position.
     */
    HybridStatus (*light)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridLight *out);
    /**
     * Since 1.1. Destroys the block as Vanilla's `destroyBlock`: it becomes the fluid it
     * holds; `flags` from `destroy_flag`. The loot is rolled with `tool`
     * (`item_stack::EMPTY`: none) and `breaker` (nil: none), without a drop event.
     * Writes whether the block changed; air does not.
     */
    HybridStatus (*destroy)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridItemStack tool, HybridUuid breaker, uint32_t flags, HybridBool *out);
    /**
     * Since 1.1. The loot the block would drop when broken with `tool` by `breaker`
     * (`Block.getDrops`), rolled once with a random of its own; nothing changes.
     */
    HybridStatus (*drops)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridItemStack tool, HybridUuid breaker, const HybridListSink_ItemStack *out);
    /**
     * Since 1.1. A redstone signal at `pos` (`signal_kind`; `face` from `face`,
     * ignored by `DIRECT_TO` and `NEIGHBOR`), 0 to 15.
     */
    HybridStatus (*signal)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, uint32_t face, uint32_t kind, uint32_t *out);
    /**
     * Since 1.1. Bone meal on the block (`BoneMealItem.applyBonemeal` without an item or a
     * player; `face` from `face` for water plants): writes whether it was used.
     */
    HybridStatus (*bone_meal)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, uint32_t face, HybridBool *out);
    /**
     * Since 1.1. Runs one tick of the block now (`tick_kind`).
     */
    HybridStatus (*tick_block)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, uint32_t kind);
    /**
     * Since 1.2. Whether `state` could stay at `pos` (`BlockState.canSurvive`: its
     * support), as Bukkit's `Block.canPlace` asks; nothing changes.
     */
    HybridStatus (*can_survive)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBlockState state, HybridBool *out);
    /**
     * Since 1.2. Rings the bell at `pos` (`BellBlock.attemptToRing`): `entity` rings it
     * (nil: none), `face` from `face` is the side it is hit on (any other value: the
     * bell's facing). Writes whether it rang; a block that is no bell does not.
     */
    HybridStatus (*ring_bell)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridUuid entity, uint32_t face, HybridBool *out);
    /**
     * Since 1.3. The state of the bell at `pos`; `status::NOT_FOUND` for a block that is
     * no bell.
     */
    HybridStatus (*bell)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBellState *out);
    /**
     * Since 1.3. Releases the bees of the beehive or bee nest at `pos` as Paper's
     * `releaseBees(state, BEE_RELEASED, true)`: `releaseOccupant` also at night, in rain
     * and with a blocked front. Writes the bees that came out;
     * `status::NOT_FOUND` for a block that is no hive.
     */
    HybridStatus (*release_bees)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, const HybridListSink_Uuid *out);
    /**
     * Since 1.3. The bee `bee` of the same world enters the hive at `pos` as `addOccupant`
     * (it leaves its vehicle, passengers and lead and is saved into the hive). Writes
     * false when the hive is full; `status::NOT_FOUND` for a block that is no hive,
     * `status::INVALID_ARGUMENT` for an entity that is no bee.
     */
    HybridStatus (*add_bee)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridUuid bee, HybridBool *out);
    /**
     * Since 1.4. Whether a face of a state gives a support (`isFaceSturdy` on an empty
     * level; `face` from `face`, `support` from `support_type`).
     */
    HybridStatus (*face_sturdy)(HybridPluginId plugin, HybridBlockState state, uint32_t face, uint32_t support, HybridBool *out);
    /**
     * Since 1.4. The collision boxes of a state at `pos` without an entity
     * (`getCollisionShape`), relative to the block's corner: the random offset of bamboo
     * and pointed dripstone at `pos` included.
     */
    HybridStatus (*state_shape)(HybridPluginId plugin, HybridBlockState state, HybridBlockPos pos, const HybridListSink_Aabb *out);
    /**
     * Since 1.5. A dispenser or dropper dispenses once as on a redstone pulse
     * (`dispenseFrom`, Bukkit's `Dispenser.dispense` and `Dropper.drop`); false for
     * another block.
     */
    HybridStatus (*dispense)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBool *out);
    /**
     * Since 1.5. The song of the jukebox at `pos` stops (`JukeboxSongPlayer.stop`); its
     * disc stays in. False for another block or a jukebox that plays nothing.
     */
    HybridStatus (*stop_jukebox)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBool *out);
    /**
     * Since 1.5. The part of the block at `pos` the player `player` of this world breaks
     * per tick (`getDestroyProgress`, Bukkit's `Block.getBreakSpeed`): its main hand,
     * equipment, mining attributes, effects, water and ground.
     */
    HybridStatus (*destroy_progress)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridUuid player, float *out);
    /**
     * Since 1.5. Whether the block at `pos` suffocates entities in it
     * (`BlockState.isSuffocating`).
     */
    HybridStatus (*is_suffocating)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBool *out);
    /**
     * Since 1.6. A property of the block position (`block_prop`);
     * `status::INVALID_ARGUMENT` where the block has none.
     */
    HybridStatus (*prop)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, uint32_t prop, HybridValue *out);
    /**
     * Since 1.6. Sets a property of the block position (`block_prop`).
     */
    HybridStatus (*set_prop)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, uint32_t prop, const HybridValue *value);
    /**
     * Since 1.7. Runs an action of the block at `pos` (`block_action`); the
     * `Value` it wrote. `status::NOT_LOADED` outside loaded chunks.
     */
    HybridStatus (*act)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, const HybridBlockActionSpec *spec, HybridValue *out);
    /**
     * Since 1.9. The world's read key: while it stays the same, the world's blocks and
     * its set of loaded chunks stay the same, whatever changes them (ticks, plugins,
     * players, world generation, other threads), so reads made under one key can be kept
     * until it changes. A key that differs says something may have changed, not what.
     */
    HybridStatus (*read_key)(HybridContext *ctx, HybridWorldHandle world, HybridReadKey *out);
    /**
     * Since 1.10. A heightmap of the loaded chunk `chunk_x`, `chunk_z` in one call: for
     * each of its 256 columns (index `x + z * 16` of the chunk's own coordinates) the
     * first Y above the highest matching block (the world's minimum Y for none), as
     * Vanilla's `getHeight` answers; Bukkit's `getHighestBlockYAt` is one less. `out`
     * holds 256 entries. `status::NOT_LOADED` for a chunk that is not loaded.
     */
    HybridStatus (*heights)(HybridContext *ctx, HybridWorldHandle world, int32_t chunk_x, int32_t chunk_z, uint32_t heightmap, HybridItemsMut_i32 out);
    /**
     * Since 1.10. A persistent data value (one element) of the block entity at `pos`;
     * `status::NOT_FOUND` when there is none or no block entity. Keys as for entities;
     * saved with the block entity in `PublicBukkitValues` as Bukkit servers save it, so
     * values of their worlds stay.
     */
    HybridStatus (*data)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridStr key, const HybridListSink_DataValue *out);
    /**
     * Since 1.10. Sets a persistent data value of the block entity at `pos` (no event, no
     * block update); `status::NOT_FOUND` without a block entity.
     */
    HybridStatus (*set_data)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridStr key, const HybridDataValue *value);
    /**
     * Since 1.10. Removes a persistent data value of the block entity at `pos`; OK when
     * there is none.
     */
    HybridStatus (*remove_data)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridStr key);
    /**
     * Since 1.10. The persistent data keys of the block entity at `pos`.
     */
    HybridStatus (*data_keys)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, const HybridListSink_Str *out);
    /**
     * Since 1.10. `entity_nbt` as binary NBT (an uncompressed compound with an empty
     * name), without formatting text.
     */
    HybridStatus (*entity_nbt_bytes)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, const HybridByteSink *out);
    /**
     * Since 1.10. `merge_entity_nbt` from binary NBT (an uncompressed compound with an
     * empty name).
     */
    HybridStatus (*merge_entity_nbt_bytes)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, HybridBytes nbt);
    /**
     * Since 1.12. Commit state and block entity together before physics. False for
     * a type or identity mismatch. A later physics change does not undo success.
     */
    HybridStatus (*update_state)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, const HybridBlockUpdate *spec, HybridBool *out);
};

/**
 * Chunks of a world.
 */
/* Tier: common. */
#define HYBRID_CHUNKS_NAME "hybrid.chunks"
#define HYBRID_CHUNKS_MAJOR 1
#define HYBRID_CHUNKS_MINOR 4
struct HybridChunks {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * How far a chunk is loaded (`chunk_state`).
     */
    HybridStatus (*state)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, uint32_t *out);
    /**
     * Loads a chunk now, generating it when it never was: the owner waits. It stays loaded
     * only as long as the world keeps it (a ticket keeps it longer).
     */
    HybridStatus (*load)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z);
    /**
     * Force-loads (non-zero) a chunk or ends it, as `/forceload` (saved with the world).
     */
    HybridStatus (*set_force_loaded)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, HybridBool loaded);
    /**
     * Adds (non-zero) or removes the plugin's ticket on a chunk: it stays loaded and
     * ticking while a plugin holds one (not saved; dropped when the plugin is disabled).
     */
    HybridStatus (*set_ticket)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, HybridBool held);
    /**
     * Captures a chunk for `capture_nbt`: a full chunk in memory as it is now (a shared
     * copy, cheap), any other its saved record. Writes the capture's handle.
     * `status::INVALID_ARGUMENT` outside the world's coordinate limits.
     */
    /* Tier: extension. */
    HybridStatus (*capture)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, uint64_t *out);
    /**
     * Completes a capture: the chunk as Vanilla's chunk NBT, as a region file holds it (a
     * named root with an empty name, uncompressed); `status::NOT_FOUND` for a chunk
     * that was never saved or an unknown handle. Frees the handle, also on failure. From
     * any thread but a world's owner: it may wait for storage.
     */
    /* Tier: extension. */
    HybridStatus (*capture_nbt)(HybridPluginId plugin, uint64_t capture, const HybridByteSink *out);
    /**
     * Reads whole sections of a chunk (`ChunkData`: blocks as palette and indices,
     * biomes, block entities). `status::NOT_LOADED` for a chunk that is not loaded (see
     * `batch_flag::LOAD`), `status::INVALID_ARGUMENT` for a section outside the
     * world's height. A read-only context (an event fired while the world ticks, such as a
     * chunk's load event) reads a chunk that is loaded too; one that `LOAD` would
     * have to load first is `status::WRONG_OWNER` there.
     */
    HybridStatus (*read)(HybridContext *ctx, HybridWorldHandle world, HybridChunkData *data);
    /**
     * Writes whole sections of a chunk (`ChunkData`): blocks, biomes and block entity
     * data. Light and heightmaps are recomputed; players get each changed section once.
     * `status::INVALID_ARGUMENT` for an unknown block state or biome id, a palette index
     * out of range or a section outside the world's height; nothing is written then.
     */
    HybridStatus (*write)(HybridContext *ctx, HybridWorldHandle world, HybridChunkData *data);
    /**
     * `read` from a thread that runs no plugin callback (the plugin's own threads): it is
     * queued to the world's owner, runs between the world's ticks and the call waits.
     * `status::WRONG_OWNER` from a callback (waiting there could deadlock).
     */
    /* Tier: extension. */
    HybridStatus (*read_queued)(HybridPluginId plugin, HybridWorldHandle world, HybridChunkData *data);
    /**
     * `write` from a thread that runs no plugin callback, as `read_queued`.
     */
    /* Tier: extension. */
    HybridStatus (*write_queued)(HybridPluginId plugin, HybridWorldHandle world, HybridChunkData *data);
    /**
     * Loads a chunk without waiting, from any thread (1.1): the world loads it, or
     * generates it with `chunk_request_flag::GENERATE`, in its parallel chunk pipeline
     * like the chunks of its players, and `spec.run` runs on the chunk's owner once the
     * request ended. Writes the request's id. `status::INVALID_ARGUMENT` outside the
     * world's coordinate limits; when refused, `spec.drop` does not run.
     */
    HybridStatus (*request)(HybridPluginId plugin, HybridWorldHandle world, int32_t x, int32_t z, uint32_t flags, const HybridChunkRequestSpec *spec, uint64_t *out);
    /**
     * Since 1.2. Unloads a chunk soon (`World.unloadChunk`): one that no ticket keeps
     * loaded (no player sees it, not force-loaded, no plugin ticket) unloads within the
     * next two ticks instead of after the world's unload delay, its entities and block
     * entities written back first; without `save` its block changes since the last save
     * are not saved. Answers 0 when a ticket keeps it loaded, non-zero otherwise (also for
     * a chunk that is not loaded).
     */
    HybridStatus (*unload)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, HybridBool save, HybridBool *out);
    /**
     * Since 1.2. Whether a chunk is force-loaded (`/forceload`, `set_force_loaded`).
     */
    HybridStatus (*is_force_loaded)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, HybridBool *out);
    /**
     * Since 1.2. The force-loaded chunks, each packed as Vanilla's `ChunkPos.toLong`: x in
     * the low 32 bits, z in the high ones.
     */
    HybridStatus (*force_loaded)(HybridContext *ctx, HybridWorldHandle world, const HybridListSink_i64 *out);
    /**
     * Since 1.2. Sends a chunk again to the players that see it (`World.refreshChunk`),
     * with their next chunk batch. Answers whether the chunk is loaded.
     */
    HybridStatus (*refresh)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, HybridBool *out);
    /**
     * Since 1.3. The structures whose starts reach into a chunk (Bukkit's
     * `Chunk.getStructures`: the chunk's structure references), each with the box of its
     * pieces; only starts in loaded chunks. `status::NOT_LOADED` for a chunk that is not
     * loaded.
     */
    HybridStatus (*structures)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, const HybridListSink_StructureRef *out);
    /**
     * Since 1.3. Sets the ticks players spent in a loaded chunk (`InhabitedTime`, which
     * makes local difficulty grow); saved with the chunk. `status::NOT_LOADED` for a
     * chunk that is not loaded, `status::INVALID_ARGUMENT` for a negative time.
     */
    HybridStatus (*set_inhabited_time)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, int64_t ticks);
    /**
     * Since 1.3. The light of a loaded chunk: for each section from the bottom up 2048
     * bytes of sky light, then for each section 2048 bytes of block light, as Vanilla's
     * `DataLayer` packs them (index `y << 8 | z << 4 | x`, the low nibble first). Sky
     * light reads as the client reads it (full light above the highest data, none in a
     * world without sky). `status::NOT_LOADED` for a chunk that is not loaded.
     */
    HybridStatus (*light)(HybridContext *ctx, HybridWorldHandle world, int32_t x, int32_t z, const HybridByteSink *out);
    /**
     * Since 1.3. The loaded (full) chunks, packed as `Chunks::force_loaded` packs them.
     */
    HybridStatus (*loaded)(HybridContext *ctx, HybridWorldHandle world, const HybridListSink_i64 *out);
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
    HybridStatus (*capture_queued)(HybridPluginId plugin, HybridWorldHandle world, HybridItems_i64 chunks, HybridItemsMut_u64 out);
    /**
     * Since 1.4. Frees a capture without completing it; nothing for an unknown handle.
     */
    /* Tier: extension. */
    HybridStatus (*release_capture)(HybridPluginId plugin, uint64_t capture);
};

/**
 * Item stacks.
 */
/* Tier: common. */
#define HYBRID_ITEMS_NAME "hybrid.items"
#define HYBRID_ITEMS_MAJOR 1
#define HYBRID_ITEMS_MINOR 2
struct HybridItems {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * A new stack of an item type; `status::NOT_FOUND` for an unknown item.
     */
    HybridStatus (*create)(HybridPluginId plugin, HybridKey kind, uint32_t count, HybridItemStack *out);
    /**
     * A stack from SNBT as `/give` writes it (`{id:"minecraft:stone",count:3}`); checked
     * as Vanilla's codec reads it.
     */
    HybridStatus (*from_snbt)(HybridPluginId plugin, HybridStr snbt, HybridItemStack *out);
    /**
     * A stack as SNBT.
     */
    HybridStatus (*to_snbt)(HybridPluginId plugin, HybridItemStack stack, HybridStrBuf *out);
    /**
     * A stack from binary NBT (an uncompressed compound with an empty name, as Vanilla
     * saves stacks).
     */
    HybridStatus (*from_nbt)(HybridPluginId plugin, HybridBytes nbt, HybridItemStack *out);
    /**
     * A stack as binary NBT.
     */
    HybridStatus (*to_nbt)(HybridPluginId plugin, HybridItemStack stack, const HybridByteSink *out);
    /**
     * An independent copy of a stack.
     */
    HybridStatus (*copy)(HybridPluginId plugin, HybridItemStack stack, HybridItemStack *out);
    /**
     * Releases a stack the plugin owns.
     */
    HybridStatus (*release)(HybridPluginId plugin, HybridItemStack stack);
    /**
     * The item type (`key::NONE` for the empty stack).
     */
    HybridStatus (*kind)(HybridPluginId plugin, HybridItemStack stack, HybridKey *out);
    /**
     * The count (0 for the empty stack).
     */
    HybridStatus (*count)(HybridPluginId plugin, HybridItemStack stack, uint32_t *out);
    /**
     * Sets the count; 0 empties the stack.
     */
    HybridStatus (*set_count)(HybridPluginId plugin, HybridItemStack stack, uint32_t count);
    /**
     * Whether two stacks are of the same item with the same components (counts aside).
     */
    HybridStatus (*same)(HybridPluginId plugin, HybridItemStack a, HybridItemStack b, HybridBool *out);
    /**
     * A data component as SNBT, e.g. `minecraft:custom_name`, defaults of the item type
     * included; `status::NOT_FOUND` when the stack has none.
     */
    HybridStatus (*component)(HybridPluginId plugin, HybridItemStack stack, HybridStr name, HybridStrBuf *out);
    /**
     * Sets a data component from SNBT (empty removes it, also a default); the value is
     * checked as Vanilla's codec reads it.
     */
    HybridStatus (*set_component)(HybridPluginId plugin, HybridItemStack stack, HybridStr name, HybridStr snbt);
    /**
     * A persistent data value (one element), stored in `minecraft:custom_data`
     * (`PublicBukkitValues`); `status::NOT_FOUND` when there is none. Keys as for
     * entities.
     */
    HybridStatus (*data)(HybridPluginId plugin, HybridItemStack stack, HybridStr key, const HybridListSink_DataValue *out);
    /**
     * Sets a persistent data value.
     */
    HybridStatus (*set_data)(HybridPluginId plugin, HybridItemStack stack, HybridStr key, const HybridDataValue *value);
    /**
     * Removes a persistent data value; OK when there is none.
     */
    HybridStatus (*remove_data)(HybridPluginId plugin, HybridItemStack stack, HybridStr key);
    /**
     * The persistent data keys.
     */
    HybridStatus (*data_keys)(HybridPluginId plugin, HybridItemStack stack, const HybridListSink_Str *out);
    /**
     * Since 1.1. A copy of `stack` enchanted as an enchanting table at `levels` levels
     * does (`EnchantmentHelper.enchantItem`: a book becomes an enchanted book) with a
     * random of `seed`; `treasure` draws from every enchantment, else from
     * `#minecraft:in_enchanting_table`. An item that takes no enchantment stays as it is.
     */
    HybridStatus (*enchant_with_levels)(HybridPluginId plugin, HybridItemStack stack, int32_t levels, HybridBool treasure, int64_t seed, HybridItemStack *out);
    /**
     * Since 1.1. A copy of `stack` damaged by `amount` as `hurtAndBreak` damages it: the
     * enchantments' `item_damage` effects (Unbreaking) first, the empty stack when it
     * breaks; `infinite` for an owner with infinite materials (creative players), which
     * damages nothing.
     */
    HybridStatus (*damage_item)(HybridPluginId plugin, HybridItemStack stack, int32_t amount, HybridBool infinite, HybridItemStack *out);
    /**
     * Since 1.1. The ticks a furnace burns the stack as fuel (`FuelValues.burnDuration`),
     * 0 for no fuel.
     */
    HybridStatus (*fuel_ticks)(HybridPluginId plugin, HybridItemStack stack, int32_t *out);
    /**
     * Since 1.2. The components the stack sets or removes against its item type's
     * defaults, as binary NBT (an uncompressed compound with an empty name) as Vanilla
     * saves a stack's `components`: a removed default as an empty compound under
     * `!name`. An empty compound for a stack with only defaults.
     */
    HybridStatus (*components)(HybridPluginId plugin, HybridItemStack stack, const HybridByteSink *out);
    /**
     * Since 1.2. Replaces all components the stack sets or removes with those of `nbt`
     * (as `components` writes them); checked as Vanilla's codec reads them, nothing
     * changes on an error.
     */
    HybridStatus (*set_components)(HybridPluginId plugin, HybridItemStack stack, HybridBytes nbt);
    /**
     * Since 1.2. Puts a component back to its item type's default (set or removed
     * before); `set_component` with an empty text removes it instead.
     */
    HybridStatus (*reset_component)(HybridPluginId plugin, HybridItemStack stack, HybridStr name);
};

/**
 * Items of entities and menus. Slots of entities are named as `/item` names them
 * (`container.0`, `weapon.mainhand`, `armor.head`, `enderchest.3`, ...); slots of menus
 * are numbered as click events report them.
 */
/* Tier: common. */
#define HYBRID_INVENTORIES_NAME "hybrid.inventories"
#define HYBRID_INVENTORIES_MAJOR 1
#define HYBRID_INVENTORIES_MINOR 6
struct HybridInventories {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * A copy of the stack in a slot of an entity (the empty stack for an empty slot).
     */
    HybridStatus (*slot)(HybridContext *ctx, HybridUuid holder, HybridStr slot, HybridItemStack *out);
    /**
     * Puts a copy of a stack into a slot of an entity (`item_stack::EMPTY` clears it).
     */
    HybridStatus (*set_slot)(HybridContext *ctx, HybridUuid holder, HybridStr slot, HybridItemStack stack);
    /**
     * Gives a player a copy of a stack as `/give` does (what does not fit drops).
     */
    HybridStatus (*give)(HybridContext *ctx, HybridUuid player, HybridItemStack stack);
    /**
     * Opens a plugin menu for a player (its old menu closes) and writes the container id.
     * Clicks fire `INVENTORY_CLICK` marked as a plugin menu; uncancelled clicks move items
     * as in a chest.
     */
    HybridStatus (*open_menu)(HybridContext *ctx, HybridUuid player, const HybridMenuSpec *spec, uint32_t *out);
    /**
     * A copy of the stack in a slot of the player's open menu (any menu).
     */
    HybridStatus (*menu_slot)(HybridContext *ctx, HybridUuid player, uint32_t slot, HybridItemStack *out);
    /**
     * Puts a copy of a stack into a slot of the player's open menu.
     */
    HybridStatus (*set_menu_slot)(HybridContext *ctx, HybridUuid player, uint32_t slot, HybridItemStack stack);
    /**
     * Closes the player's open menu.
     */
    HybridStatus (*close_menu)(HybridContext *ctx, HybridUuid player);
    /**
     * Since 1.1. Creates a container of `size` empty slots (at most 54) that plugin menus
     * show (`MenuSpec::container`): every viewer's menu shows and changes the same slots,
     * and they stay when the menus close. Returns its handle; it lives until released.
     */
    HybridStatus (*create_container)(HybridPluginId plugin, uint32_t size, uint64_t *out);
    /**
     * Since 1.1. Releases a container: menus open over it keep it until they close.
     */
    HybridStatus (*release_container)(HybridPluginId plugin, uint64_t container);
    /**
     * Since 1.1. A copy of the stack in a slot of a container.
     */
    HybridStatus (*container_slot)(HybridPluginId plugin, uint64_t container, uint32_t slot, HybridItemStack *out);
    /**
     * Since 1.1. Puts a copy of a stack into a slot of a container; the menus over it show
     * it with their next tick. Callable from any thread and inside events.
     */
    HybridStatus (*set_container_slot)(HybridPluginId plugin, uint64_t container, uint32_t slot, HybridItemStack stack);
    /**
     * Since 1.1. The version of a container's slots: it changes with every change, by
     * plugins or by clicks.
     */
    HybridStatus (*container_version)(HybridPluginId plugin, uint64_t container, uint64_t *out);
    /**
     * Since 1.1. Changes the title of the player's open menu (`InventoryView.setTitle`):
     * the screen opens again with it and keeps its slots and cursor.
     */
    HybridStatus (*set_menu_title)(HybridContext *ctx, HybridUuid player, HybridText title);
    /**
     * Since 1.1. A copy of the stack on the player's cursor (in its open menu or its own
     * inventory).
     */
    HybridStatus (*menu_cursor)(HybridContext *ctx, HybridUuid player, HybridItemStack *out);
    /**
     * Since 1.1. Puts a copy of a stack on the player's cursor and sends it.
     */
    HybridStatus (*set_menu_cursor)(HybridContext *ctx, HybridUuid player, HybridItemStack stack);
    /**
     * Since 1.2. A data slot of the player's open menu as its screen shows it
     * (`ContainerData`: a furnace's burn and cook times, an anvil's level cost, an
     * enchanting table's costs and seed, a beacon's levels and powers, ...).
     */
    HybridStatus (*menu_data)(HybridContext *ctx, HybridUuid player, uint32_t index, int32_t *out);
    /**
     * Since 1.2. Changes a data slot of the player's open menu as `ContainerData.set`
     * does (a furnace's or brewing stand's times, a lectern's page, ... go to the block)
     * and sends it with the next tick.
     */
    HybridStatus (*set_menu_data)(HybridContext *ctx, HybridUuid player, uint32_t index, int32_t value);
    /**
     * Since 1.2. The name typed into the player's open anvil menu.
     */
    HybridStatus (*anvil_text)(HybridContext *ctx, HybridUuid player, HybridStrBuf *out);
    /**
     * Since 1.2. The anvil fields of the player's open anvil menu.
     */
    HybridStatus (*anvil)(HybridContext *ctx, HybridUuid player, HybridAnvilState *out);
    /**
     * Since 1.2. Changes the anvil fields of the player's open anvil menu; they count from
     * its next result.
     */
    HybridStatus (*set_anvil)(HybridContext *ctx, HybridUuid player, const HybridAnvilState *state);
    /**
     * Since 1.3. The recipe the result of the player's open crafting table, smithing
     * table or stonecutter comes from (Bukkit's `CraftingInventory.getRecipe`);
     * `status::NOT_FOUND` without one.
     */
    HybridStatus (*menu_recipe)(HybridContext *ctx, HybridUuid player, HybridKey *out);
    /**
     * Since 1.3. The player's open merchant menu; `status::NOT_FOUND` without one.
     */
    HybridStatus (*merchant)(HybridContext *ctx, HybridUuid player, HybridMerchantMenuInfo *out);
    /**
     * Since 1.3. The offers of the player's open plugin merchant (`MenuSpec::offers`) as
     * they are now, uses included, as an SNBT list; `status::NOT_FOUND` without one.
     */
    HybridStatus (*menu_offers)(HybridContext *ctx, HybridUuid player, HybridStrBuf *out);
    /**
     * Since 1.4. `AbstractContainerMenu.broadcastChanges` of the player's open menu (its
     * own inventory without one) now: the changed slots of its inventory fire
     * `INVENTORY_SLOT_CHANGE` and their `inventory_changed` triggers within the call
     * instead of with the player's next tick, which then does not report them again.
     * Nothing changed: no events. `status::NOT_FOUND` for a player not in the world.
     */
    HybridStatus (*broadcast_changes)(HybridContext *ctx, HybridUuid player);
    /**
     * Since 1.5. Moves up to `count` items from slot `from` to slot `to` of an entity in
     * one step and writes how many moved: into an empty slot, or onto a stack of the same
     * item and components up to its maximum stack size; 0 when nothing fits. Nothing can
     * see or interrupt a state between the two slots, so items are never copied or lost
     * (prefer it to `slot` and `set_slot`, which a failure between the calls can turn into
     * a copy). `status::INVALID_ARGUMENT` for one slot twice or a slot the entity lacks.
     */
    HybridStatus (*move_slot)(HybridContext *ctx, HybridUuid holder, HybridStr from, HybridStr to, uint32_t count, uint32_t *out);
    /**
     * Since 1.5. Swaps the stacks of two slots of an entity in one step.
     */
    HybridStatus (*swap_slots)(HybridContext *ctx, HybridUuid holder, HybridStr a, HybridStr b);
    /**
     * Since 1.5. Moves up to `count` items from a slot of an entity into a slot of a
     * container of `create_container` in one step, as `move_slot` does, and writes how many
     * moved. The container is locked meanwhile: no click of a menu over it sees a state
     * between the two.
     */
    HybridStatus (*take_into)(HybridContext *ctx, HybridUuid holder, HybridStr slot, uint64_t container, uint32_t container_slot, uint32_t count, uint32_t *out);
    /**
     * Since 1.6. The number of slots of a holder; `status::NOT_FOUND` when it is gone
     * (or, for `BLOCK` and `BLOCK_ENTITY`, its block is no container or not loaded).
     */
    HybridStatus (*holder_size)(HybridContext *ctx, const HybridHolder *holder, uint32_t *out);
    /**
     * Since 1.6. Copies of the stacks of the slots `first` to `first + out.len - 1` of a
     * holder, as new handles of the plugin (`item_stack::EMPTY` for an empty slot) in
     * one call. Block containers read as they are: a chest whose loot table was not
     * rolled yet reads empty. `status::INVALID_ARGUMENT` for slots beyond the holder.
     */
    HybridStatus (*slots)(HybridContext *ctx, const HybridHolder *holder, uint32_t first, HybridItemsMut_ItemStack out);
    /**
     * Since 1.6. Puts copies of `stacks` into the slots from `first` on in one call, as
     * Vanilla's `Container.setItem` does: a block container first rolls its loot table,
     * a stack is cut to its maximum size, a furnace's input restarts its cooking, a
     * jukebox plays its record, a bookshelf changes its state; then the container
     * `setChanged`s once (comparators read it again, the chunk saves it), as a hopper's
     * transfer. A player's slots and menus are sent. No events.
     * `status::INVALID_ARGUMENT` for slots beyond the holder.
     */
    HybridStatus (*set_slots)(HybridContext *ctx, const HybridHolder *holder, uint32_t first, HybridItems_ItemStack stacks);
    /**
     * Since 1.6. The offers of a merchant: a villager's or wandering trader's (`ENTITY`,
     * as it holds them: none before a player first traded with it) or those of the
     * player's open merchant menu (`MENU`, uses counted as they are now).
     * `status::NOT_FOUND` for no merchant.
     */
    HybridStatus (*offers)(HybridContext *ctx, const HybridHolder *holder, const HybridListSink_MerchantOffer *out);
    /**
     * Since 1.6. Replaces the offers of a villager or wandering trader (`ENTITY`) or of the
     * player's open plugin merchant (`MENU`, `MenuSpec::offers`); players trading with it
     * see the new offers at once, and the result slot of their menu is made again from
     * them. At most 1024 offers.
     */
    HybridStatus (*set_offers)(HybridContext *ctx, const HybridHolder *holder, HybridItems_MerchantOffer offers);
};

/**
 * Live menus with an explicit owner independent of the viewer.
 */
/* Tier: common. */
#define HYBRID_MENU_TARGETS_NAME "hybrid.menu_targets"
#define HYBRID_MENU_TARGETS_MAJOR 1
#define HYBRID_MENU_TARGETS_MINOR 0
struct HybridMenuTargets {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The identity of the block entity at this position. Replacement invalidates the identity.
     */
    HybridStatus (*identity)(HybridContext *ctx, HybridWorldHandle world, HybridBlockPos pos, uint32_t *out);
    /**
     * Open a validated live binding and return the window id. A trader must be free.
     */
    HybridStatus (*open_target)(HybridContext *ctx, HybridUuid player, const HybridMenuTarget *target, HybridStr name, HybridText title, uint32_t *out);
    /**
     * Close only the given session. A superseded close has no effect.
     */
    HybridStatus (*close_target)(HybridContext *ctx, HybridUuid player, uint64_t session, HybridBool *out);
    /**
     * Opens a binding across worlds in a global callback, with both worlds lent.
     */
    HybridStatus (*open_remote)(HybridContext *ctx, HybridUuid player, const HybridMenuTarget *target, HybridStr name, HybridText title, uint32_t *out);
    /**
     * Closes a cross-world session while the worlds are lent, releasing its owner immediately.
     */
    HybridStatus (*close_remote)(HybridContext *ctx, HybridUuid player, uint64_t session, HybridBool *out);
};

/**
 * Tracks player contributions to virtual inventories, independent of their viewers.
 */
/* Tier: common. */
#define HYBRID_MENU_STORAGE_NAME "hybrid.menu_storage"
#define HYBRID_MENU_STORAGE_MAJOR 1
#define HYBRID_MENU_STORAGE_MINOR 1
struct HybridMenuStorage {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Start tracking player deposits. Existing stacks belong to the plugin.
     */
    HybridStatus (*track)(HybridPluginId plugin, uint64_t container);
    /**
     * Outstanding deposits when no menu holds the container. One line per contribution,
     * with zero-based slot, decimal count and the owner's 32 hexadecimal UUID digits.
     * The caller must retain exclusive ownership until it releases the container.
     */
    HybridStatus (*deposits)(HybridPluginId plugin, uint64_t container, HybridStrBuf *out);
    /**
     * Attach empty fallback storage to an unrestricted block session. A double
     * chest uses one handle per half. Zero denotes an absent second half.
     */
    HybridStatus (*attach)(HybridContext *ctx, HybridUuid player, uint64_t session, uint64_t first, uint64_t second);
    /**
     * Return the entire stack only if it fits. False leaves the inventory unchanged.
     */
    HybridStatus (*restore)(HybridContext *ctx, HybridUuid player, HybridItemStack stack, HybridBool *out);
    /**
     * Commit a saved stack and its unique receipt together before exposing the items.
     * Replaying the last receipt succeeds without adding anything. Finish cleanup
     * before starting another receipt for this player. False means no room.
     */
    HybridStatus (*restore_saved)(HybridContext *ctx, HybridUuid player, HybridItemStack stack, HybridUuid receipt, HybridBool *out);
};

/**
 * Recipes of the data packs and of plugins. Plugin recipes go through the same recipe
 * manager; after a change every player gets the recipes and the recipe book again
 * (changes are applied together at the next tick). A plugin's recipes go when it is
 * disabled. From any thread.
 */
/* Tier: common. */
#define HYBRID_RECIPES_NAME "hybrid.recipes"
#define HYBRID_RECIPES_MAJOR 1
#define HYBRID_RECIPES_MINOR 4
struct HybridRecipes {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The ids of all loaded recipes.
     */
    HybridStatus (*list)(HybridPluginId plugin, const HybridListSink_Str *out);
    /**
     * A recipe (one element); `status::NOT_FOUND` for an unknown id. Special recipes
     * report `recipe_type::UNKNOWN` with their result only.
     */
    HybridStatus (*info)(HybridPluginId plugin, HybridStr key, const HybridListSink_Recipe *out);
    /**
     * Adds a recipe of the plugin (a key without a namespace gets the plugin's id); false
     * when a recipe of that id exists. `status::INVALID_ARGUMENT` for a recipe the
     * recipe manager rejects.
     */
    HybridStatus (*add)(HybridPluginId plugin, const HybridRecipe *recipe, HybridBool *out);
    /**
     * Removes a recipe a plugin added; false when there is none of that id. Since 1.1 also
     * a data pack's recipe (Bukkit's `removeRecipe`), until the server stops; a key
     * without a namespace names the plugin's recipe first, then the `minecraft` one.
     */
    HybridStatus (*remove)(HybridPluginId plugin, HybridStr key, HybridBool *out);
    /**
     * Discovers (non-zero) or forgets a recipe for a player, as `/recipe give` and
     * `/recipe take`; false when it changed nothing.
     */
    HybridStatus (*discover)(HybridContext *ctx, HybridUuid player, HybridStr key, HybridBool discovered, HybridBool *out);
    /**
     * The ids of the recipes a player has discovered.
     */
    HybridStatus (*discovered)(HybridContext *ctx, HybridUuid player, const HybridListSink_Str *out);
    /**
     * Since 1.1. Removes every recipe, the data packs' and the plugins' (Bukkit's
     * `clearRecipes`), until the server stops; recipes added after it stay.
     */
    HybridStatus (*clear)(HybridPluginId plugin);
    /**
     * Since 1.2. Crafts the items of a crafting grid (3 by 3 for 9 items, 2 by 2 for 4, row
     * by row; empty slots as `item_stack::EMPTY`) as a crafting table would in the world
     * (Bukkit's `craftItemResult`): nothing when no recipe matches, else first the result
     * (`assemble`), then for each slot of the grid what stays there after the craft
     * (`getRemainingItems`, e.g. empty buckets). `status::INVALID_ARGUMENT` for a grid of
     * another size. The grid's stacks stay the caller's.
     */
    HybridStatus (*craft)(HybridContext *ctx, HybridWorldHandle world, HybridItems_ItemStack grid, const HybridListSink_ItemStack *out);
    /**
     * Since 1.2. The id of the recipe `Recipes::craft` would use for the grid;
     * `status::NOT_FOUND` when none matches.
     */
    HybridStatus (*craft_recipe)(HybridContext *ctx, HybridWorldHandle world, HybridItems_ItemStack grid, HybridStrBuf *out);
};

/**
 * The advancements of the data packs and the progress of players.
 */
/* Tier: common. */
#define HYBRID_ADVANCEMENTS_NAME "hybrid.advancements"
#define HYBRID_ADVANCEMENTS_MAJOR 1
#define HYBRID_ADVANCEMENTS_MINOR 2
struct HybridAdvancements {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The ids of all advancements.
     */
    HybridStatus (*list)(HybridPluginId plugin, const HybridListSink_Str *out);
    /**
     * An advancement (one element); `status::NOT_FOUND` for an unknown id.
     */
    HybridStatus (*info)(HybridPluginId plugin, HybridStr key, const HybridListSink_AdvancementInfo *out);
    /**
     * A player's progress of an advancement: every criterion.
     */
    HybridStatus (*progress)(HybridContext *ctx, HybridUuid player, HybridStr key, const HybridListSink_CriterionProgress *out);
    /**
     * Since 1.1. Adds an advancement from its JSON (as a data pack's advancement file,
     * read by the same parser); false when one of this id exists, `status::INVALID` for
     * JSON the parser rejects. It stays over `/reload` until `remove`; every online
     * player gets the new tree.
     */
    HybridStatus (*load)(HybridPluginId plugin, HybridStr key, HybridStr json, HybridBool *out);
    /**
     * Since 1.1. Removes an advancement `load` added (false for others and unknown ids);
     * its children leave the tree with it.
     */
    HybridStatus (*remove)(HybridPluginId plugin, HybridStr key, HybridBool *out);
    /**
     * Since 1.2. Shows the player a toast as a completed advancement shows it, without an
     * advancement: an icon, a title and the frame; nothing is saved and no message goes
     * to the chat.
     */
    HybridStatus (*toast)(HybridPluginId plugin, HybridUuid player, const HybridToastSpec *spec);
};

/**
 * Tasks on owners.
 */
/* Tier: core. */
#define HYBRID_SCHEDULER_NAME "hybrid.scheduler"
#define HYBRID_SCHEDULER_MAJOR 1
#define HYBRID_SCHEDULER_MINOR 0
struct HybridScheduler {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Schedules a task; writes its id. From any thread.
     */
    HybridStatus (*schedule)(HybridPluginId plugin, const HybridTaskSpec *spec, uint64_t *out);
    /**
     * Cancels a task; its `drop` runs.
     */
    HybridStatus (*cancel)(HybridPluginId plugin, uint64_t task);
    /**
     * The owner of the calling context (`owner::BACKGROUND` outside of game owners).
     */
    HybridStatus (*current)(HybridContext *ctx, HybridOwner *out);
    /**
     * The owner of an entity now: a task on it may touch the entity.
     */
    HybridStatus (*of_entity)(HybridPluginId plugin, HybridUuid entity, HybridOwner *out);
};

/**
 * Packets, plugin channels and transactions.
 */
/* Tier: common. */
#define HYBRID_NETWORK_NAME "hybrid.network"
#define HYBRID_NETWORK_MAJOR 1
#define HYBRID_NETWORK_MINOR 3
struct HybridNetwork {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds a packet listener; writes its handle. At any time and from any thread. Packet
     * types without a listener cost the server nothing.
     */
    HybridStatus (*subscribe)(HybridPluginId plugin, const HybridPacketSpec *spec, uint64_t *out);
    /**
     * Removes a packet listener by its handle; calls that are running finish first.
     */
    HybridStatus (*unsubscribe)(HybridPluginId plugin, uint64_t listener);
    /**
     * The id of a packet by its name in a state (`packet_state`) and direction
     * (`packet_direction`), e.g. `set_entity_data`. Ids change between Minecraft
     * versions, names rarely.
     */
    HybridStatus (*packet_id)(HybridPluginId plugin, uint32_t state, uint32_t direction, HybridStr name, int32_t *out);
    /**
     * The name of a packet by its id.
     */
    HybridStatus (*packet_name)(HybridPluginId plugin, uint32_t state, uint32_t direction, int32_t id, HybridStrBuf *out);
    /**
     * The protocol version packet bodies are encoded for.
     */
    HybridStatus (*protocol_version)(HybridPluginId plugin, int32_t *out);
    /**
     * Sends a play packet body (`id` + fields, the server's protocol version) to a player,
     * in order with the server's packets from this thread; flags from `packet_send`.
     */
    HybridStatus (*send)(HybridPluginId plugin, HybridUuid player, HybridBytes body, uint32_t flags);
    /**
     * Feeds a serverbound play packet body into a player's connection as if the client
     * sent it: it passes the packet listeners (unless `packet_send::SKIP_LISTENERS`),
     * the validating decoder and the player's rate limits. `status::INVALID_ARGUMENT`
     * for a body that does not decode, `status::LIMIT` while too many fed packets wait.
     */
    HybridStatus (*receive)(HybridPluginId plugin, HybridUuid player, HybridBytes body, uint32_t flags);
    /**
     * Registers a channel the plugin receives plugin messages on, e.g. `myplugin:sync`
     * (at most `network_limits::MAX_CHANNELS`).
     */
    HybridStatus (*register_channel)(HybridPluginId plugin, HybridStr channel);
    /**
     * Sends a plugin message (custom payload) to a player (at most 1 MiB).
     */
    HybridStatus (*send_plugin_message)(HybridPluginId plugin, HybridUuid player, HybridStr channel, HybridBytes data);
    /**
     * Adds a transaction handler; writes its handle. A transaction is a `ping` with an id
     * from `transaction_id::FIRST` up; its answer reaches the handlers of the plugin that
     * sent it, never the packet listeners or the server.
     */
    HybridStatus (*subscribe_transactions)(HybridPluginId plugin, const HybridTransactionSpec *spec, uint64_t *out);
    /**
     * Removes a transaction handler by its handle; calls that are running finish first.
     */
    HybridStatus (*unsubscribe_transactions)(HybridPluginId plugin, uint64_t handler);
    /**
     * Sends a transaction to a player, in order with the packets sent from this thread, and
     * writes its id. `status::WRONG_PHASE` without a transaction handler.
     */
    HybridStatus (*send_transaction)(HybridPluginId plugin, HybridUuid player, int32_t *out);
    /**
     * Since 1.1. Sends a packet body (`id` + fields, the server's protocol version, of the
     * connection's current `packet_state`) to a connection (`PacketEvent::connection`)
     * in any state from the handshake on, in order with the connection's packets and past
     * the packet listeners: a plugin that answers in the server's place before the login
     * (a protocol translator). `status::NOT_FOUND` for a closed connection,
     * `status::INVALID_ARGUMENT` for an empty or oversized body.
     */
    HybridStatus (*send_connection)(HybridPluginId plugin, uint64_t connection, HybridBytes body, uint32_t flags);
    /**
     * Since 1.1. Feeds a serverbound packet body into a connection as if the client sent
     * it, in the connection's current state (login and configuration included): the server
     * handles it like the client's own, after the packets read before it; past the packet
     * listeners. `status::NOT_FOUND` for a closed connection, `status::LIMIT` while too
     * many fed packets wait.
     */
    HybridStatus (*receive_connection)(HybridPluginId plugin, uint64_t connection, HybridBytes body, uint32_t flags);
    /**
     * Since 1.1. Keeps a connection in the configuration state: the server sends
     * `finish_configuration` only once every hold on it is released (Paper's
     * configuration tasks), at the latest when the configuration times out. A plugin holds
     * a connection at most once. `status::WRONG_PHASE` once the connection has left
     * configuration, `status::NOT_FOUND` for a closed connection.
     */
    HybridStatus (*hold_configuration)(HybridPluginId plugin, uint64_t connection);
    /**
     * Since 1.1. Releases the plugin's hold on a connection; nothing when it holds none.
     */
    HybridStatus (*release_configuration)(HybridPluginId plugin, uint64_t connection);
    /**
     * Since 1.2. Sends a player in play back to configuration (`start_configuration`,
     * as Paper's `reenterConfiguration`); the plugin holds the connection there as with
     * `hold_configuration` until it releases it. `status::WRONG_PHASE` for a player not
     * in play, `status::NOT_FOUND` for one not online.
     */
    HybridStatus (*reconfigure)(HybridPluginId plugin, HybridUuid player);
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
    HybridStatus (*set_login_profile)(HybridPluginId plugin, uint64_t connection, HybridUuid uuid, HybridStr name, HybridStr properties);
};

/**
 * Providers of replaceable systems.
 */
/* Tier: common. */
#define HYBRID_SLOTS_NAME "hybrid.slots"
#define HYBRID_SLOTS_MAJOR 1
#define HYBRID_SLOTS_MINOR 6
struct HybridSlots {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds a chunk generator (`load` only); `status::ERROR` when the name or the slot is
     * taken.
     */
    HybridStatus (*generator)(HybridPluginId plugin, const HybridGeneratorSpec *spec);
    /**
     * Adds a chunk populator (`load` only; several per server, in load order).
     */
    HybridStatus (*populator)(HybridPluginId plugin, const HybridPopulatorSpec *spec);
    /**
     * Becomes the permission provider (`load` only; one per server).
     */
    HybridStatus (*permissions)(HybridPluginId plugin, HybridPermissionFn provider, const void *user);
    /**
     * Since 1.2. Becomes the server's player data store (`load` only; declare
     * `provides = ["player-data"]`; one per server): the players' data, statistics and
     * advancements are read and written through it instead of the world's files.
     * `status::ERROR` when the slot is taken.
     */
    HybridStatus (*player_data)(HybridPluginId plugin, const HybridPlayerDataSpec *spec);
    /**
     * Since 1.6. Registers a location-aware provider in the same slot as `permissions`.
     */
    HybridStatus (*permissions_with_location)(HybridPluginId plugin, HybridPermissionWithLocationFn provider, const void *user);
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
#define HYBRID_HOSTING_NAME "hybrid.hosting"
#define HYBRID_HOSTING_MAJOR 1
#define HYBRID_HOSTING_MINOR 2
struct HybridHosting {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Replaces the plugins this plugin hosts (at most
     * `hosting_limits::MAX_HOSTED_PLUGINS`; none clears them), from any thread. On
     * `status::INVALID_ARGUMENT` (bad UTF-8, too long, too many) the previous list stays.
     */
    HybridStatus (*set_hosted)(HybridPluginId plugin, HybridItems_HostedPlugin plugins);
    /**
     * The path of Mojang's server jar of this Minecraft version, checked against the
     * pinned SHA-1; downloaded into the server's cache first when needed, which blocks
     * (call it from `load` or a background thread, never from a tick).
     * `status::ERROR` when the jar cannot be had.
     */
    HybridStatus (*vanilla_server_jar)(HybridPluginId plugin, HybridStrBuf *out);
    /**
     * Reserves `count` (1 to 2^20) consecutive network entity ids from the server's
     * counter and writes the first: ids for entities that exist only in packets a plugin
     * sends, so they never collide with the server's own. From any thread.
     */
    HybridStatus (*reserve_entity_ids)(HybridPluginId plugin, uint32_t count, int32_t *out);
    /**
     * Since 1.1. Adds a child plugin in the state `child_state::LOADING` and writes its
     * id; at most `hosting_limits::MAX_HOSTED_PLUGINS` per plugin, from any thread. Its
     * data folder is `<data_dir>/<id>/` of the hosting plugin. `status::INVALID_ARGUMENT`
     * for a bad or used id.
     */
    HybridStatus (*add_child)(HybridPluginId plugin, const HybridChildPlugin *child, HybridPluginId *out);
    /**
     * Since 1.1. Removes a child: calls that are running finish first, then its handlers,
     * tasks, packet listeners, services and commands are dropped as at an unload (queued
     * tasks never run) and its id is refused from then on. The hosting plugin's removal
     * removes its children.
     */
    HybridStatus (*remove_child)(HybridPluginId plugin, HybridPluginId child);
    /**
     * Since 1.1. Changes the state of a child (`child_state`).
     */
    HybridStatus (*set_child_state)(HybridPluginId plugin, HybridPluginId child, uint32_t state);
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
    HybridStatus (*set_hang_report)(HybridPluginId plugin, const HybridHangReport *report);
};

/**
 * Bedrock players and forms.
 */
/* Tier: extension. */
#define HYBRID_BEDROCK_NAME "hybrid.bedrock"
#define HYBRID_BEDROCK_MAJOR 1
#define HYBRID_BEDROCK_MINOR 0
struct HybridBedrock {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * What the frontend knows about a player who joined through it (one element);
     * `status::NOT_FOUND` for a Java player or one not online. From any thread.
     */
    HybridStatus (*player)(HybridPluginId plugin, HybridUuid player, const HybridListSink_BedrockPlayer *out);
    /**
     * Sends a form (its JSON as the Bedrock form protocol defines it, with `type` `form`,
     * `modal` or `custom_form`, at most `form_limits::MAX_FORM_JSON` bytes) and writes
     * its id; the answer comes as the event `BEDROCK_FORM_RESPONSE`.
     * `status::NOT_FOUND` for a Java player, `status::INVALID_ARGUMENT` for invalid
     * JSON, `status::LIMIT` when the player has too many open forms. From any thread.
     */
    HybridStatus (*send_form)(HybridPluginId plugin, HybridUuid player, HybridStr json, uint32_t *out);
};

/**
 * Loot tables of the loaded data packs (Vanilla's and those of other packs).
 */
/* Tier: common. */
#define HYBRID_LOOT_NAME "hybrid.loot"
#define HYBRID_LOOT_MAJOR 1
#define HYBRID_LOOT_MINOR 0
struct HybridLoot {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * `LootTable.getRandomItems`: the stacks of a roll of the table `table` (e.g.
     * `minecraft:chests/simple_dungeon`) in a world, split by max stack size; the handles
     * are the plugin's. `status::NOT_FOUND` for an unknown table, an entity of
     * `loot_flag::ENTITY` that is not in the world.
     */
    HybridStatus (*roll)(HybridContext *ctx, HybridWorldHandle world, HybridKey table, const HybridLootParams *params, const HybridListSink_ItemStack *out);
};

/**
 * The raids of a world.
 */
/* Tier: common. */
#define HYBRID_RAIDS_NAME "hybrid.raids"
#define HYBRID_RAIDS_MAJOR 1
#define HYBRID_RAIDS_MINOR 0
struct HybridRaids {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The raids of a world.
     */
    HybridStatus (*list)(HybridContext *ctx, HybridWorldHandle world, const HybridListSink_RaidInfo *out);
    /**
     * The raiders of a raid, every wave; `status::NOT_FOUND` for an unknown raid.
     */
    HybridStatus (*raiders)(HybridContext *ctx, HybridWorldHandle world, uint32_t id, const HybridListSink_Uuid *out);
    /**
     * The heroes of a raid (players who fought in it); `status::NOT_FOUND` for an
     * unknown raid.
     */
    HybridStatus (*heroes)(HybridContext *ctx, HybridWorldHandle world, uint32_t id, const HybridListSink_Uuid *out);
    /**
     * Sets a raid's bad omen level (0 to 5); whether the raid exists.
     */
    HybridStatus (*set_bad_omen)(HybridContext *ctx, HybridWorldHandle world, uint32_t id, uint32_t level, HybridBool *out);
};

/**
 * The server's maps (`filled_map` items name them by their `map_id`).
 */
/* Tier: common. */
#define HYBRID_MAPS_NAME "hybrid.maps"
#define HYBRID_MAPS_MAJOR 1
#define HYBRID_MAPS_MINOR 0
struct HybridMaps {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * The state of a map; `status::NOT_FOUND` for an id without map data.
     */
    HybridStatus (*info)(HybridPluginId plugin, int32_t id, HybridMapInfo *out);
    /**
     * Changes a map's state; its holders get the whole map again.
     */
    HybridStatus (*set_info)(HybridPluginId plugin, int32_t id, const HybridMapInfo *info);
    /**
     * A new map of a dimension around a block position as `MapItem.createNewSavedData`
     * (the centre snaps to the scale's grid; `flags`: `map_flag::TRACKING_POSITION`,
     * `map_flag::UNLIMITED_TRACKING`); writes its id.
     */
    HybridStatus (*create)(HybridPluginId plugin, HybridKey dimension, int32_t x, int32_t z, uint32_t scale, uint32_t flags, int32_t *out);
    /**
     * The map's colours (`map_limits::COLORS` map colour ids, row by row) into `out`.
     */
    HybridStatus (*colors)(HybridPluginId plugin, int32_t id, HybridItemsMut_u8 out);
    /**
     * The players the map's updates go to now (carrying it or seeing it in a frame).
     */
    HybridStatus (*holders)(HybridPluginId plugin, int32_t id, const HybridListSink_Uuid *out);
    /**
     * Whether a plugin draws the map (Bukkit's `MapRenderer`s): the server then sends its
     * holders no colours of its own (markers still), the plugin sends its pixels.
     */
    HybridStatus (*set_plugin_drawn)(HybridPluginId plugin, int32_t id, HybridBool drawn);
};

/**
 * Callbacks into a plugin while chunks generate.
 */
/* Tier: common. */
#define HYBRID_WORLDGEN_NAME "hybrid.worldgen"
#define HYBRID_WORLDGEN_MAJOR 1
#define HYBRID_WORLDGEN_MINOR 0
struct HybridWorldgen {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Adds transformers to the structure part whose `STRUCTURE_GENERATE` event the
     * calling handler runs for, after those added before (each gets what the earlier
     * made); `status::WRONG_PHASE` outside such a handler. The part is placed with them
     * unless the event ends cancelled; `drop` is called either way.
     */
    HybridStatus (*transform)(HybridPluginId plugin, const HybridStructureTransformer *spec);
};

/**
 * What only the clients a plugin names see. Every function works from any thread and is
 * sent to a viewer in order with the game's packets; a viewer that is offline is skipped
 * (one named alone: `status::NOT_FOUND`). Handles (bars, boards, fake entities, tab
 * entries) belong to the plugin that made them; the host takes them from every viewer
 * when the plugin releases them or is disabled, and forgets a viewer when it leaves.
 */
/* Tier: common. */
#define HYBRID_CLIENT_NAME "hybrid.client"
#define HYBRID_CLIENT_MAJOR 1
#define HYBRID_CLIENT_MINOR 1
struct HybridClient {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * A boss bar of the plugin, shown to nobody yet; writes its handle.
     */
    HybridStatus (*bar_create)(HybridPluginId plugin, const HybridBarSpec *spec, uint64_t *out);
    /**
     * Changes a boss bar; its viewers see the change.
     */
    HybridStatus (*bar_set)(HybridPluginId plugin, uint64_t bar, const HybridBarSpec *spec);
    /**
     * Shows (non-zero) a boss bar to players or takes it from them. The host shows it
     * again after a reconfiguration.
     */
    HybridStatus (*bar_show)(HybridPluginId plugin, uint64_t bar, HybridItems_Uuid viewers, HybridBool shown);
    /**
     * Takes a boss bar from its viewers and frees its handle.
     */
    HybridStatus (*bar_release)(HybridPluginId plugin, uint64_t bar);
    /**
     * A scoreboard of the plugin (Bukkit's `getNewScoreboard`), shown to nobody yet;
     * writes its handle. Handle 0 names the main scoreboard in `Client::board_show`.
     * Like the main one, a board sends its viewers the objectives that are in a display
     * slot, and every team.
     */
    HybridStatus (*board_create)(HybridPluginId plugin, uint64_t *out);
    /**
     * Adds an objective to a board, or changes the one of that name (its criterion is
     * `dummy`).
     */
    HybridStatus (*board_objective)(HybridPluginId plugin, uint64_t board, const HybridObjectiveSpec *spec);
    /**
     * Removes an objective of a board with its scores.
     */
    HybridStatus (*board_objective_remove)(HybridPluginId plugin, uint64_t board, HybridStr name);
    /**
     * Shows an objective of a board in a display slot (`display_slot` of
     * `hybrid.scoreboard`); an empty name clears the slot.
     */
    HybridStatus (*board_display)(HybridPluginId plugin, uint64_t board, uint32_t slot, HybridStr objective);
    /**
     * Sets a holder's score in an objective of a board.
     */
    HybridStatus (*board_score)(HybridPluginId plugin, uint64_t board, HybridStr objective, HybridStr holder, const HybridScoreSpec *spec);
    /**
     * Resets a holder's score in an objective of a board (empty objective: in all).
     */
    HybridStatus (*board_score_reset)(HybridPluginId plugin, uint64_t board, HybridStr objective, HybridStr holder);
    /**
     * Adds a team to a board, or changes the one of that name.
     */
    HybridStatus (*board_team)(HybridPluginId plugin, uint64_t board, const HybridTeamSpec *spec);
    /**
     * Removes a team of a board.
     */
    HybridStatus (*board_team_remove)(HybridPluginId plugin, uint64_t board, HybridStr name);
    /**
     * Puts holders (player names, entity UUIDs as text) into a team of a board, leaving
     * their team of that board (`add` non-zero), or takes them out of it.
     */
    HybridStatus (*board_team_members)(HybridPluginId plugin, uint64_t board, HybridStr team, HybridItems_Str holders, HybridBool add);
    /**
     * Shows a board to a player instead of the scoreboard it sees (Bukkit's
     * `setScoreboard`); 0 shows the main scoreboard again. The player gets no changes of
     * the main scoreboard while it sees a board; the host shows the board again after a
     * reconfiguration. A board of another plugin is `status::NOT_FOUND`.
     */
    HybridStatus (*board_show)(HybridPluginId plugin, HybridUuid player, uint64_t board);
    /**
     * Frees a board; its viewers see the main scoreboard again.
     */
    HybridStatus (*board_release)(HybridPluginId plugin, uint64_t board);
    /**
     * Shows a player a world border of its own (null: the border of its world again).
     * The host keeps it over world changes, respawns and reconfigurations until it is
     * cleared or the player leaves; a growing or shrinking border goes on from where it is.
     * The world's border changes no longer reach the player while it has its own.
     */
    HybridStatus (*set_border)(HybridPluginId plugin, HybridUuid player, const HybridClientBorder *border);
    /**
     * One-shot: an animation of the entity with network id `entity` (a fake entity's
     * too) for players.
     */
    HybridStatus (*animate)(HybridPluginId plugin, int32_t entity, const HybridAnimationSpec *spec, HybridItems_Uuid viewers);
    /**
     * One-shot: the breaking progress of a block as seen from the entity `source` (a
     * network id; one progress per source), `stage` 0 to 9; any other stage removes it.
     * Viewers in another world are skipped.
     */
    HybridStatus (*block_damage)(HybridPluginId plugin, HybridWorldHandle world, HybridBlockPos pos, int32_t source, int32_t stage, HybridItems_Uuid viewers);
    /**
     * One-shot: a level event in a world for players; no viewers: the players of the world
     * within 64 blocks (all of them with `level_event_flag::GLOBAL`).
     */
    HybridStatus (*level_event)(HybridPluginId plugin, HybridWorldHandle world, const HybridLevelEventSpec *spec, HybridItems_Uuid viewers);
    /**
     * One-shot: the health, food and saturation the player's display shows, until the game
     * sends its own.
     */
    HybridStatus (*show_health)(HybridPluginId plugin, HybridUuid player, float health, int32_t food, float saturation);
    /**
     * One-shot: the experience bar (progress 0 to 1), level and total the player's display
     * shows, until the game sends its own.
     */
    HybridStatus (*show_experience)(HybridPluginId plugin, HybridUuid player, float progress, int32_t level, int32_t total);
    /**
     * One-shot: an effect the player's client shows on the entity `entity` (a network id;
     * the player's own shows in its HUD).
     */
    HybridStatus (*show_effect)(HybridPluginId plugin, HybridUuid player, int32_t entity, const HybridShownEffect *spec);
    /**
     * One-shot: the player's client no longer shows the effect on the entity.
     */
    HybridStatus (*hide_effect)(HybridPluginId plugin, HybridUuid player, int32_t entity, HybridKey effect);
    /**
     * One-shot: the player sees through the eyes of the entity `entity` (a network id; its
     * own id: its own eyes again), as a spectator does.
     */
    HybridStatus (*camera)(HybridPluginId plugin, HybridUuid player, int32_t entity);
    /**
     * One-shot: clears the player's title (`reset` non-zero: also its times).
     */
    HybridStatus (*clear_title)(HybridPluginId plugin, HybridUuid player, HybridBool reset);
    /**
     * One-shot: shows the player a screen (`screen`).
     */
    HybridStatus (*show_screen)(HybridPluginId plugin, HybridUuid player, uint32_t screen);
    /**
     * One-shot: turns the player's view.
     */
    HybridStatus (*look_at)(HybridPluginId plugin, HybridUuid player, const HybridLookSpec *spec);
    /**
     * One-shot: the permission level (0 to 4) the player's client believes it has (what
     * its game mode switcher and debug keys offer), until the server sends its own.
     */
    HybridStatus (*show_op_level)(HybridPluginId plugin, HybridUuid player, uint32_t level);
    /**
     * One-shot: the data of a block entity as the player's client shows it (a sign's text,
     * a banner's patterns, a skull's profile), `kind` a key of a block entity type,
     * `nbt` its saved data as binary NBT, until the block changes.
     */
    HybridStatus (*show_block_entity)(HybridPluginId plugin, HybridUuid player, HybridBlockPos pos, HybridKey kind, HybridBytes nbt);
    /**
     * A fake entity of the plugin in a world, seen by nobody yet; writes its network id
     * (unique among all entities of the server). Kinds the server does not model are
     * `status::UNSUPPORTED`.
     */
    HybridStatus (*fake_spawn)(HybridPluginId plugin, const HybridFakeEntitySpec *spec, int32_t *out);
    /**
     * Moves a fake entity, also into another world.
     */
    HybridStatus (*fake_move)(HybridPluginId plugin, int32_t id, const HybridLocation *to);
    /**
     * Merges binary NBT into a fake entity's data (as `/data merge entity`); its viewers
     * see the change.
     */
    HybridStatus (*fake_data)(HybridPluginId plugin, int32_t id, HybridBytes nbt);
    /**
     * Sets the items a fake entity shows in its equipment slots (`equipment_slot` of
     * `hybrid.players`; the host copies the stacks).
     */
    HybridStatus (*fake_equipment)(HybridPluginId plugin, int32_t id, HybridItems_EquipmentItem items);
    /**
     * Lets players see a fake entity (`shown` non-zero) or not. A viewer sees it while it
     * is in the fake's world within its range; the host spawns it again after a world
     * change, a respawn and a reconfiguration.
     */
    HybridStatus (*fake_show)(HybridPluginId plugin, int32_t id, HybridItems_Uuid viewers, HybridBool shown);
    /**
     * Removes a fake entity from its viewers and frees its id.
     */
    HybridStatus (*fake_remove)(HybridPluginId plugin, int32_t id);
    /**
     * Adds a tab list entry of the plugin, or changes the one with its UUID, for players;
     * no viewers: for everyone, also players that join later. Viewers keep it over
     * reconfigurations until it is removed.
     */
    HybridStatus (*tab_entry)(HybridPluginId plugin, const HybridTabEntry *entry, HybridItems_Uuid viewers);
    /**
     * Removes a tab list entry of the plugin from players; no viewers: from everyone, and
     * frees it.
     */
    HybridStatus (*tab_remove)(HybridPluginId plugin, HybridUuid uuid, HybridItems_Uuid viewers);
    /**
     * Lists (non-zero) or unlists the online player `player` in the tab list of `viewer`
     * (Paper's `unlistPlayer`): kept while the viewer is online, also when the player
     * joins again.
     */
    HybridStatus (*tab_listed)(HybridPluginId plugin, HybridUuid viewer, HybridUuid player, HybridBool listed);
    /**
     * One-shot: shows players what a map canvas draws (Bukkit's `MapRenderer`s): colours
     * of an area and the cursors of the map with id `map`.
     */
    HybridStatus (*map_update)(HybridPluginId plugin, int32_t map, const HybridMapUpdate *spec, HybridItems_Uuid viewers);
    /**
     * Stores a cookie on the player's client (up to `client_limits::MAX_COOKIE` bytes);
     * the client keeps it over transfers to other servers.
     */
    HybridStatus (*store_cookie)(HybridPluginId plugin, HybridUuid player, HybridStr key, HybridBytes value);
    /**
     * Sets the links of the player's pause menu.
     */
    HybridStatus (*server_links)(HybridPluginId plugin, HybridUuid player, HybridItems_ServerLink links);
    /**
     * Changes the extra chat completions of the player's client (`completion_action`).
     */
    HybridStatus (*chat_completions)(HybridPluginId plugin, HybridUuid player, uint32_t action, HybridItems_Str entries);
    /**
     * Since 1.1. Asks the player's client for a cookie it stores; its answer comes as
     * `COOKIE_RESPONSE` (also when it has none).
     */
    HybridStatus (*request_cookie)(HybridPluginId plugin, HybridUuid player, HybridStr key);
};

/**
 * Structure templates: loading, capturing, placing and saving.
 */
/* Tier: common. */
#define HYBRID_STRUCTURES_NAME "hybrid.structures"
#define HYBRID_STRUCTURES_MAJOR 1
#define HYBRID_STRUCTURES_MINOR 0
struct HybridStructures {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * A template from a structure file: binary NBT, gzip compressed (as `.nbt` files
     * are) or not, of any data version the server can upgrade; writes its handle.
     * `status::INVALID` for data that is no structure file.
     */
    HybridStatus (*load)(HybridPluginId plugin, HybridBytes nbt, uint64_t *out);
    /**
     * The structure file of a template, gzip compressed as `.nbt` files are, with the
     * server's data version.
     */
    HybridStatus (*save)(HybridPluginId plugin, uint64_t template, const HybridByteSink *out);
    /**
     * The template the server knows by a key, e.g. `minecraft:igloo/top`: one stored with
     * `Structures::store`, one in `generated/` of the main world, then the data packs'
     * (as `/place template` finds it); writes a new handle of it. `status::NOT_FOUND`
     * for none.
     */
    HybridStatus (*find)(HybridPluginId plugin, HybridStr key, uint64_t *out);
    /**
     * A template of the blocks (with their block entities' data) of an area of a world,
     * structure voids left out, and with `capture_flag::ENTITIES` of the entities in it
     * (players excepted), as a structure block saves it; writes its handle. The world is
     * not changed.
     */
    HybridStatus (*capture)(HybridContext *ctx, HybridWorldHandle world, HybridBlockBox area, uint32_t flags, uint64_t *out);
    /**
     * Places a template into a world as `/place template` does: blocks with their block
     * entities' data (what a block there held before is cleared, not dropped), entities
     * with new UUIDs, neighbours updated. Only loaded chunks change. Writes whether
     * anything was placed. `status::INVALID` for an unknown rotation, mirror or
     * palette, or an integrity outside 0 to 1.
     */
    HybridStatus (*place)(HybridContext *ctx, HybridWorldHandle world, uint64_t template, const HybridPlaceSpec *spec, HybridBool *out);
    /**
     * What a template holds.
     */
    HybridStatus (*info)(HybridPluginId plugin, uint64_t template, HybridTemplateInfo *out);
    /**
     * Frees a template's handle.
     */
    HybridStatus (*release)(HybridPluginId plugin, uint64_t template);
    /**
     * Makes a template the one the server knows by a key (Bukkit's
     * `registerStructure`), for `Structures::find`, `/place template`, structure
     * blocks and jigsaws, until it is forgotten or the server stops; with
     * `store_flag::SAVE` also writes its file. The handle stays the plugin's.
     */
    HybridStatus (*store)(HybridPluginId plugin, HybridStr key, uint64_t template, uint32_t flags);
    /**
     * The server forgets what it knows by a key (the next `find` reads the files again);
     * with `forget_flag::DELETE` also deletes its file in `generated/`.
     */
    HybridStatus (*forget)(HybridPluginId plugin, HybridStr key, uint32_t flags);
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
#define HYBRID_TRIM_NAME "hybrid.trim"
#define HYBRID_TRIM_MAJOR 1
#define HYBRID_TRIM_MINOR 0
struct HybridTrim {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
    /**
     * Facts about a world for a trim.
     */
    HybridStatus (*world)(HybridPluginId plugin, HybridWorldHandle world, HybridTrimWorld *out);
    /**
     * The id of the plugin generator that makes the world's chunks; empty for the
     * server's own generation.
     */
    HybridStatus (*generator)(HybridPluginId plugin, HybridWorldHandle world, HybridStrBuf *out);
    /**
     * The world's dimension key, e.g. `minecraft:overworld` (it names the world's undo
     * stores).
     */
    HybridStatus (*dimension)(HybridPluginId plugin, HybridWorldHandle world, HybridStrBuf *out);
    /**
     * The regions of the world with a file in `folder` (`trim_folder`), sorted.
     */
    HybridStatus (*regions)(HybridPluginId plugin, HybridWorldHandle world, uint32_t folder, const HybridListSink_TrimRegion *out);
    /**
     * Every stored chunk of a region with what the rules say about it: chunks players
     * spent more than `max_inhabited_ticks` near, and chunks with block entities or
     * entities of players, unknown or unreadable data are kept. Changes nothing.
     */
    HybridStatus (*scan_region)(HybridPluginId plugin, HybridWorldHandle world, int32_t x, int32_t z, int64_t max_inhabited_ticks, const HybridListSink_TrimChunk *out);
    /**
     * The chunks that stay around places of players and the spawn: the last positions,
     * respawn points and death locations of the player files (`protect_radius`), the world
     * spawn (`spawn_radius`; in the End 0 0) and the players in the world now (the view
     * distance and two chunks).
     */
    HybridStatus (*places)(HybridPluginId plugin, HybridWorldHandle world, int32_t protect_radius, int32_t spawn_radius, const HybridListSink_TrimArea *out);
    /**
     * The chunks that stay around the lit portals and lodestones of a POI region
     * (`protect_radius`), and POI chunks that cannot be read (radius 0).
     */
    HybridStatus (*poi_places)(HybridPluginId plugin, HybridWorldHandle world, int32_t x, int32_t z, int32_t protect_radius, const HybridListSink_TrimArea *out);
    /**
     * Makes a new trim in the world's undo store and writes its id.
     */
    HybridStatus (*run_create)(HybridPluginId plugin, HybridWorldHandle world, HybridStrBuf *out);
    /**
     * The ids of the trims in the world's undo store, oldest first, one per line (an id
     * sorts by its start).
     */
    HybridStatus (*runs)(HybridPluginId plugin, HybridWorldHandle world, HybridStrBuf *out);
    /**
     * When trim `run` was made and the size of its undo store.
     */
    HybridStatus (*run_info)(HybridPluginId plugin, HybridWorldHandle world, HybridStr run, HybridTrimRun *out);
    /**
     * A trim's `run.json` (UTF-8 JSON); `status::NOT_FOUND` for an unknown trim.
     */
    HybridStatus (*run_read)(HybridPluginId plugin, HybridWorldHandle world, HybridStr run, const HybridByteSink *out);
    /**
     * Replaces a trim's `run.json` atomically with a JSON object (at most 64 MiB); the
     * server keeps its own keys in it (`format`). `status::INVALID_ARGUMENT` for anything
     * but a JSON object.
     */
    HybridStatus (*run_write)(HybridPluginId plugin, HybridWorldHandle world, HybridStr run, HybridBytes json);
    /**
     * Deletes a trim's undo store: its chunks can no longer be put back.
     */
    HybridStatus (*run_remove)(HybridPluginId plugin, HybridWorldHandle world, HybridStr run);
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
    HybridStatus (*remove)(HybridPluginId plugin, HybridWorldHandle world, HybridStr run, HybridItems_i64 chunks, HybridItems_u64 stamps, int64_t max_inhabited_ticks, HybridTrimRemoved *out);
    /**
     * The number of undo files of trim `run` (one per region it removed chunks of).
     */
    HybridStatus (*undo_files)(HybridPluginId plugin, HybridWorldHandle world, HybridStr run, uint32_t *out);
    /**
     * Puts back the chunks of undo file `index` of trim `run` where the world holds none
     * now, on the world's owner, where they are not loaded and have no player near.
     * `status::ERROR` when the world's format changed since the trim.
     */
    HybridStatus (*restore)(HybridPluginId plugin, HybridWorldHandle world, HybridStr run, uint32_t index, HybridTrimRestored *out);
    /**
     * Makes a named backup (`label`: `a-z`, `0-9`, `-`, at most 32 bytes) and returns once
     * it is written; when a backup runs already, waits for that one instead.
     * `status::UNSUPPORTED` when backups are not set up (`backup.interval`),
     * `status::ERROR` when it failed or a plugin cancelled it.
     */
    HybridStatus (*backup)(HybridPluginId plugin, HybridStr label);
    /**
     * Whether the last ticks used most of their time: a trim waits then.
     */
    HybridStatus (*busy)(HybridPluginId plugin, HybridBool *out);
};

/**
 * Result codes (`Status`).
 */
#define HYBRID_STATUS_OK 0
#define HYBRID_STATUS_ERROR 1
#define HYBRID_STATUS_UNSUPPORTED 2
#define HYBRID_STATUS_NOT_FOUND 3
#define HYBRID_STATUS_WRONG_OWNER 4
#define HYBRID_STATUS_INVALID_ARGUMENT 5
#define HYBRID_STATUS_PANICKED 6
#define HYBRID_STATUS_WRONG_PHASE 7
#define HYBRID_STATUS_DISABLED 8
#define HYBRID_STATUS_NOT_LOADED 9
#define HYBRID_STATUS_LIMIT 10
#define HYBRID_STATUS_BUFFER_TOO_SMALL 11
#define HYBRID_STATUS_DENIED 12

/**
 * Panic strategies (`PluginInfo::panic_strategy`).
 */
#define HYBRID_PANIC_STRATEGY_UNWIND 0u
#define HYBRID_PANIC_STRATEGY_ABORT 1u

/**
 * Flags of `PluginInfo::flags`.
 */
#define HYBRID_PLUGIN_FLAG_EXCLUSIVE_LIFECYCLE 1u
#define HYBRID_PLUGIN_FLAG_REGION_SAFE 2u
#define HYBRID_PLUGIN_FLAG_CONCURRENT 4u
#define HYBRID_PLUGIN_FLAG_NAMED_LOG 8u

/**
 * Log levels.
 */
#define HYBRID_LOG_LEVEL_ERROR 1u
#define HYBRID_LOG_LEVEL_WARN 2u
#define HYBRID_LOG_LEVEL_INFO 3u
#define HYBRID_LOG_LEVEL_DEBUG 4u
#define HYBRID_LOG_LEVEL_TRACE 5u

/**
 * Text formats (`Text::format`).
 */
#define HYBRID_TEXT_FORMAT_PLAIN 0u
#define HYBRID_TEXT_FORMAT_JSON 1u

/**
 * Special keys.
 */
#define HYBRID_KEY_NONE 0u

/**
 * Special block states.
 */
#define HYBRID_BLOCK_STATE_NONE 4294967295u

/**
 * Special item stacks.
 */
#define HYBRID_ITEM_STACK_EMPTY 0ull

/**
 * Tags of `Value`.
 */
#define HYBRID_VALUE_TAG_NONE 0u
#define HYBRID_VALUE_TAG_BOOL 1u
#define HYBRID_VALUE_TAG_INT 2u
#define HYBRID_VALUE_TAG_FLOAT 3u
#define HYBRID_VALUE_TAG_VEC3 4u
#define HYBRID_VALUE_TAG_UUID 5u
#define HYBRID_VALUE_TAG_KEY 6u
#define HYBRID_VALUE_TAG_TEXT 7u

/**
 * Owners: who may touch what (`Owner::kind`).
 */
#define HYBRID_OWNER_GLOBAL 0u
#define HYBRID_OWNER_WORLD 1u
#define HYBRID_OWNER_REGION 2u
#define HYBRID_OWNER_ENTITY 3u
#define HYBRID_OWNER_BACKGROUND 4u
#define HYBRID_OWNER_EXCLUSIVE 5u

/**
 * Event priorities: handlers run from the lowest to the highest value, then monitors.
 */
#define HYBRID_PRIORITY_LOWEST -200
#define HYBRID_PRIORITY_LOW -100
#define HYBRID_PRIORITY_NORMAL 0
#define HYBRID_PRIORITY_HIGH 100
#define HYBRID_PRIORITY_HIGHEST 200
#define HYBRID_PRIORITY_MONITOR 1000

/**
 * Game modes.
 */
#define HYBRID_GAME_MODE_SURVIVAL 0u
#define HYBRID_GAME_MODE_CREATIVE 1u
#define HYBRID_GAME_MODE_ADVENTURE 2u
#define HYBRID_GAME_MODE_SPECTATOR 3u

/**
 * Hands.
 */
#define HYBRID_HAND_MAIN 0u
#define HYBRID_HAND_OFF 1u

/**
 * Block faces and directions, Vanilla's `Direction` order.
 */
#define HYBRID_FACE_DOWN 0u
#define HYBRID_FACE_UP 1u
#define HYBRID_FACE_NORTH 2u
#define HYBRID_FACE_SOUTH 3u
#define HYBRID_FACE_WEST 4u
#define HYBRID_FACE_EAST 5u

/**
 * Value types of persistent data (`DataValue::kind`), the NBT tag ids they are
 * stored as. Numbers and arrays are little-endian, strings UTF-8.
 */
#define HYBRID_DATA_TYPE_BYTE 1u
#define HYBRID_DATA_TYPE_SHORT 2u
#define HYBRID_DATA_TYPE_INT 3u
#define HYBRID_DATA_TYPE_LONG 4u
#define HYBRID_DATA_TYPE_FLOAT 5u
#define HYBRID_DATA_TYPE_DOUBLE 6u
#define HYBRID_DATA_TYPE_BYTE_ARRAY 7u
#define HYBRID_DATA_TYPE_STRING 8u
#define HYBRID_DATA_TYPE_LIST 9u
#define HYBRID_DATA_TYPE_COMPOUND 10u
#define HYBRID_DATA_TYPE_INT_ARRAY 11u
#define HYBRID_DATA_TYPE_LONG_ARRAY 12u

/**
 * Limits of persistent data.
 */
#define HYBRID_DATA_LIMITS_MAX_VALUE 65536u
#define HYBRID_DATA_LIMITS_MAX_KEYS 256u
#define HYBRID_DATA_LIMITS_MAX_KEY 256u

/**
 * Limits of the root.
 */
#define HYBRID_LIMITS_MAX_CALL_DEPTH 8u
#define HYBRID_LIMITS_MAX_SNBT 2097152u

/**
 * Flags of `BlockTypeInfo`.
 */
#define HYBRID_BLOCK_TYPE_FLAG_AIR 1u
#define HYBRID_BLOCK_TYPE_FLAG_SOLID 2u
#define HYBRID_BLOCK_TYPE_FLAG_OCCLUDING 4u
#define HYBRID_BLOCK_TYPE_FLAG_FLAMMABLE 8u
#define HYBRID_BLOCK_TYPE_FLAG_BURNABLE 16u
#define HYBRID_BLOCK_TYPE_FLAG_GRAVITY 32u
#define HYBRID_BLOCK_TYPE_FLAG_BLOCK_ENTITY 64u
#define HYBRID_BLOCK_TYPE_FLAG_REPLACEABLE 128u
#define HYBRID_BLOCK_TYPE_FLAG_LIQUID 256u
#define HYBRID_BLOCK_TYPE_FLAG_ITEM 512u
#define HYBRID_BLOCK_TYPE_FLAG_COLLISION 1024u
#define HYBRID_BLOCK_TYPE_FLAG_INTERACTABLE 2048u

/**
 * Flags of `ItemTypeInfo`.
 */
#define HYBRID_ITEM_TYPE_FLAG_EDIBLE 1u
#define HYBRID_ITEM_TYPE_FLAG_RECORD 2u
#define HYBRID_ITEM_TYPE_FLAG_COMPOSTABLE 4u

/**
 * Flags of `BlockStateInfo`. Since 1.1.
 */
#define HYBRID_BLOCK_STATE_FLAG_RANDOM_TICKS 1u
#define HYBRID_BLOCK_STATE_FLAG_REQUIRES_TOOL 2u
#define HYBRID_BLOCK_STATE_FLAG_OCCLUDING 4u
#define HYBRID_BLOCK_STATE_FLAG_SIGNAL_SOURCE 8u
#define HYBRID_BLOCK_STATE_FLAG_ANALOG_OUTPUT 16u
#define HYBRID_BLOCK_STATE_FLAG_REDSTONE_CONDUCTOR 32u

/**
 * How pistons treat a block state (`PushReaction`). Since 1.1.
 */
#define HYBRID_PUSH_REACTION_NORMAL 0u
#define HYBRID_PUSH_REACTION_DESTROY 1u
#define HYBRID_PUSH_REACTION_BLOCK 2u
#define HYBRID_PUSH_REACTION_PUSH_ONLY 3u

/**
 * Vanilla's `MobCategory`, in its order. Since 1.3.
 */
#define HYBRID_MOB_CATEGORY_MONSTER 0u
#define HYBRID_MOB_CATEGORY_CREATURE 1u
#define HYBRID_MOB_CATEGORY_AMBIENT 2u
#define HYBRID_MOB_CATEGORY_AXOLOTLS 3u
#define HYBRID_MOB_CATEGORY_UNDERGROUND_WATER_CREATURE 4u
#define HYBRID_MOB_CATEGORY_WATER_CREATURE 5u
#define HYBRID_MOB_CATEGORY_WATER_AMBIENT 6u
#define HYBRID_MOB_CATEGORY_MISC 7u

/**
 * Flags of `EntityTypeInfo`. Since 1.3.
 */
#define HYBRID_ENTITY_TYPE_FLAG_FIRE_IMMUNE 1u
#define HYBRID_ENTITY_TYPE_FLAG_SUMMONABLE 2u
#define HYBRID_ENTITY_TYPE_FLAG_FIXED_SIZE 4u
#define HYBRID_ENTITY_TYPE_FLAG_SPAWNS_FAR 8u

/**
 * Event kinds (`EventHeader::kind`) with their records.
 */
#define HYBRID_EVENT_PLAYER_JOIN 257u
#define HYBRID_EVENT_PLAYER_LEAVE 258u
#define HYBRID_EVENT_PLAYER_LOGIN 259u
#define HYBRID_EVENT_PLAYER_CHAT 260u
#define HYBRID_EVENT_PLAYER_COMMAND 261u
#define HYBRID_EVENT_PLAYERS_MOVED 262u
#define HYBRID_EVENT_PLAYER_MOVE 263u
#define HYBRID_EVENT_PLAYER_TELEPORT 264u
#define HYBRID_EVENT_PLAYER_INTERACT 265u
#define HYBRID_EVENT_PLAYER_INTERACT_ENTITY 266u
#define HYBRID_EVENT_PLAYER_ATTACK_ENTITY 267u
#define HYBRID_EVENT_PLAYER_DROP_ITEM 268u
#define HYBRID_EVENT_PLAYER_TOGGLE_SNEAK 269u
#define HYBRID_EVENT_PLAYER_TOGGLE_SPRINT 270u
#define HYBRID_EVENT_PLAYER_TOGGLE_FLIGHT 271u
#define HYBRID_EVENT_PLAYER_ITEM_HELD 272u
#define HYBRID_EVENT_PLAYER_ITEM_CONSUME 273u
#define HYBRID_EVENT_PLAYER_KICK 274u
#define HYBRID_EVENT_PLAYER_STATISTIC 275u
#define HYBRID_EVENT_PLAYER_RESOURCE_PACK 276u
#define HYBRID_EVENT_PLAYER_SWAP_HANDS 277u
#define HYBRID_EVENT_PLAYER_EXP_CHANGE 278u
#define HYBRID_EVENT_PLAYER_LAUNCH_PROJECTILE 279u
#define HYBRID_EVENT_PLAYER_FISH 280u
#define HYBRID_EVENT_PLAYER_BED_ENTER 281u
#define HYBRID_EVENT_PLAYER_BED_LEAVE 282u
#define HYBRID_EVENT_PLAYER_SPAWN_CHANGE 283u
#define HYBRID_EVENT_PLAYER_DEATH 284u
#define HYBRID_EVENT_PLAYER_RESPAWN 285u
#define HYBRID_EVENT_PLAYER_CHANGE_WORLD 286u
#define HYBRID_EVENT_PLAYER_GAME_MODE_CHANGE 287u
#define HYBRID_EVENT_PLAYER_ADVANCEMENT_DONE 288u
#define HYBRID_EVENT_PLAYER_PLUGIN_MESSAGE 289u
#define HYBRID_EVENT_PLAYER_CUSTOM_CLICK 290u
#define HYBRID_EVENT_PLAYER_ADVANCEMENT_CRITERION_REVOKE 321u
#define HYBRID_EVENT_PLAYER_ADVANCEMENT_REVOKE 322u
#define HYBRID_EVENT_PLAYER_FOOD_LEVEL_CHANGE 291u
#define HYBRID_EVENT_PLAYER_BUCKET 292u
#define HYBRID_EVENT_PLAYER_LOCALE_CHANGE 293u
#define HYBRID_EVENT_PLAYER_PICKUP_ARROW 294u
#define HYBRID_EVENT_PLAYER_EGG_THROW 295u
#define HYBRID_EVENT_PLAYER_RECIPE_BOOK_CLICK 296u
#define HYBRID_EVENT_PLAYER_ADVANCEMENT_CRITERION 297u
#define HYBRID_EVENT_PLAYER_CLIENT_OPTIONS 298u
#define HYBRID_EVENT_PLAYER_CLIENT_LOADED 299u
#define HYBRID_EVENT_PLAYER_INPUT 300u
#define HYBRID_EVENT_PLAYER_ARM_SWING 301u
#define HYBRID_EVENT_PLAYER_USE_UNKNOWN_ENTITY 302u
#define HYBRID_EVENT_PLAYER_RECIPE_BOOK_SETTINGS 303u
#define HYBRID_EVENT_PLAYER_CONNECTION_CLOSE 304u
#define HYBRID_EVENT_PLAYER_SPAWN_LOCATION 305u
#define HYBRID_EVENT_SERVER_COMMAND 306u
#define HYBRID_EVENT_UNKNOWN_COMMAND 307u
#define HYBRID_EVENT_PLAYER_PRE_LOGIN 308u
#define HYBRID_EVENT_VOICE_CONNECTED 309u
#define HYBRID_EVENT_VOICE_DISCONNECTED 310u
#define HYBRID_EVENT_VOICE_SPEAK 311u
#define HYBRID_EVENT_ENTITY_DAMAGE 513u
#define HYBRID_EVENT_ENTITY_DEATH 514u
#define HYBRID_EVENT_ENTITY_SPAWN 515u
#define HYBRID_EVENT_ENTITY_DROPS 516u
#define HYBRID_EVENT_ENTITY_TARGET 517u
#define HYBRID_EVENT_ENTITY_EXPLODE 518u
#define HYBRID_EVENT_ENTITY_PICKUP_ITEM 519u
#define HYBRID_EVENT_ENTITY_TAME 520u
#define HYBRID_EVENT_ENTITY_BREED 521u
#define HYBRID_EVENT_ENTITY_PORTAL 522u
#define HYBRID_EVENT_ENTITY_TRANSFORM 523u
#define HYBRID_EVENT_ENTITY_RESURRECT 524u
#define HYBRID_EVENT_SHEEP_DYE_WOOL 525u
#define HYBRID_EVENT_ENTITY_DROP_ITEM 526u
#define HYBRID_EVENT_ENTITY_ATTRIBUTE_CHANGE 527u
#define HYBRID_EVENT_ENTITY_PORTAL_ENTER 576u
#define HYBRID_EVENT_ENTITY_PORTAL_READY 577u
#define HYBRID_EVENT_ENTITY_PORTAL_EXIT 578u
#define HYBRID_EVENT_EQUIPMENT_CHANGE 579u
#define HYBRID_EVENT_ENTITY_REGAIN_HEALTH 528u
#define HYBRID_EVENT_ENTITY_COMBUST 529u
#define HYBRID_EVENT_ENTITY_SHOOT_BOW 530u
#define HYBRID_EVENT_ENTITY_CHANGE_BLOCK 531u
#define HYBRID_EVENT_ENTITY_EXHAUSTION 532u
#define HYBRID_EVENT_ITEM_DAMAGE 533u
#define HYBRID_EVENT_ITEM_BREAK 534u
#define HYBRID_EVENT_PLAYER_ITEM_MEND 535u
#define HYBRID_EVENT_PLAYER_LEVEL_CHANGE 536u
#define HYBRID_EVENT_ENTITY_TOGGLE 537u
#define HYBRID_EVENT_ITEM_DESPAWN 538u
#define HYBRID_EVENT_ENTITY_MERGE 539u
#define HYBRID_EVENT_PRE_CREATURE_SPAWN 540u
#define HYBRID_EVENT_ENTITY_POTION_EFFECT 541u
#define HYBRID_EVENT_GAMEPLAY_ACTION 542u
#define HYBRID_EVENT_ENTITY_AIR_CHANGE 543u
#define HYBRID_EVENT_ENTITY_WORLD_CHANGE 544u
#define HYBRID_EVENT_CLIENT_TICK_END 545u
#define HYBRID_EVENT_ENTITY_MOVE 546u
#define HYBRID_EVENT_PLAYER_CHUNK_SEND 547u
#define HYBRID_EVENT_ENTITY_COLLIDE 548u
#define HYBRID_EVENT_ENTITY_EFFECT_TICK 549u
#define HYBRID_EVENT_ENTITY_JUMP 550u
#define HYBRID_EVENT_ENTITY_PATHFIND 551u
#define HYBRID_EVENT_ENDERMAN_ATTACK_PLAYER 552u
#define HYBRID_EVENT_ENTITY_INSIDE_BLOCK 553u
#define HYBRID_EVENT_SLIME_PATHFIND 554u
#define HYBRID_EVENT_PLAYER_NATURAL_SPAWN 555u
#define HYBRID_EVENT_PROJECTILE_LAUNCH 769u
#define HYBRID_EVENT_PROJECTILE_HIT 770u
#define HYBRID_EVENT_POTION_SPLASH 771u
#define HYBRID_EVENT_AREA_EFFECT_CLOUD_APPLY 772u
#define HYBRID_EVENT_VEHICLE_ENTER 1025u
#define HYBRID_EVENT_VEHICLE_EXIT 1026u
#define HYBRID_EVENT_VEHICLE_CREATE 1027u
#define HYBRID_EVENT_VEHICLE_DAMAGE 1028u
#define HYBRID_EVENT_VEHICLE_DESTROY 1029u
#define HYBRID_EVENT_VEHICLE_MOVE 1030u
#define HYBRID_EVENT_VEHICLE_UPDATE 1031u
#define HYBRID_EVENT_VEHICLE_BLOCK_COLLISION 1032u
#define HYBRID_EVENT_VEHICLE_ENTITY_COLLISION 1033u
#define HYBRID_EVENT_BLOCK_BREAK 1281u
#define HYBRID_EVENT_BLOCK_PLACE 1282u
#define HYBRID_EVENT_BLOCK_DROP 1283u
#define HYBRID_EVENT_BLOCK_GROW 1284u
#define HYBRID_EVENT_BLOCK_FORM 1285u
#define HYBRID_EVENT_BLOCK_SPREAD 1286u
#define HYBRID_EVENT_BLOCK_FADE 1287u
#define HYBRID_EVENT_LEAVES_DECAY 1288u
#define HYBRID_EVENT_BLOCK_FLUID_FLOW 1289u
#define HYBRID_EVENT_BLOCK_BURN 1290u
#define HYBRID_EVENT_BLOCK_IGNITE 1291u
#define HYBRID_EVENT_BLOCK_FERTILIZE 1292u
#define HYBRID_EVENT_STRUCTURE_GROW 1293u
#define HYBRID_EVENT_BLOCK_PISTON 1294u
#define HYBRID_EVENT_SIGN_CHANGE 1295u
#define HYBRID_EVENT_BLOCK_DISPENSE 1296u
#define HYBRID_EVENT_BLOCK_RECEIVE_GAME_EVENT 1297u
#define HYBRID_EVENT_NOTE_PLAY 1298u
#define HYBRID_EVENT_BELL_RING 1299u
#define HYBRID_EVENT_BELL_RESONATE 1300u
#define HYBRID_EVENT_TNT_PRIME 1301u
#define HYBRID_EVENT_SPONGE_ABSORB 1302u
#define HYBRID_EVENT_MOISTURE_CHANGE 1303u
#define HYBRID_EVENT_CAULDRON_LEVEL_CHANGE 1304u
#define HYBRID_EVENT_FLUID_LEVEL_CHANGE 1305u
#define HYBRID_EVENT_BLOCK_PHYSICS 1306u
#define HYBRID_EVENT_BLOCK_DAMAGE 1307u
#define HYBRID_EVENT_BLOCK_DAMAGE_ABORT 1308u
#define HYBRID_EVENT_BLOCK_CAN_BUILD 1309u
#define HYBRID_EVENT_BLOCK_DISPENSE_ARMOR 1310u
#define HYBRID_EVENT_BLOCK_SHEAR_ENTITY 1311u
#define HYBRID_EVENT_BLOCK_DISPENSE_LOOT 1312u
#define HYBRID_EVENT_BLOCK_REDSTONE 1313u
#define HYBRID_EVENT_ENTITY_BLOCK_FORM 1314u
#define HYBRID_EVENT_SCULK_BLOOM 1315u
#define HYBRID_EVENT_VAULT_DISPLAY_ITEM 1316u
#define HYBRID_EVENT_VAULT_CHANGE_STATE 1317u
#define HYBRID_EVENT_BEACON_ACTIVATE 1318u
#define HYBRID_EVENT_BEACON_DEACTIVATE 1319u
#define HYBRID_EVENT_BEACON_APPLY_EFFECT 1320u
#define HYBRID_EVENT_BLOCK_BREAK_BLOCK 1321u
#define HYBRID_EVENT_BLOCK_BREAK_PROGRESS 1322u
#define HYBRID_EVENT_BLOCK_FAILED_DISPENSE 1323u
#define HYBRID_EVENT_BLOCK_PRE_DISPENSE 1324u
#define HYBRID_EVENT_DRAGON_EGG_FORM 1325u
#define HYBRID_EVENT_PLAYER_SHEAR_BLOCK 1326u
#define HYBRID_EVENT_TARGET_HIT 1327u
#define HYBRID_EVENT_BLOCK_DESTROY 1328u
#define HYBRID_EVENT_COMPOST_ITEM 1329u
#define HYBRID_EVENT_BLOCK_PHYSICS_BATCH 1330u
#define HYBRID_EVENT_INVENTORY_OPEN 1537u
#define HYBRID_EVENT_INVENTORY_CLICK 1538u
#define HYBRID_EVENT_INVENTORY_DRAG 1539u
#define HYBRID_EVENT_INVENTORY_CLOSE 1540u
#define HYBRID_EVENT_CRAFT_PREPARE 1541u
#define HYBRID_EVENT_CRAFT_ITEM 1542u
#define HYBRID_EVENT_ANVIL_PREPARE 1543u
#define HYBRID_EVENT_FURNACE_SMELT 1544u
#define HYBRID_EVENT_FURNACE_BURN 1545u
#define HYBRID_EVENT_FURNACE_EXTRACT 1546u
#define HYBRID_EVENT_INVENTORY_MOVE_ITEM 1547u
#define HYBRID_EVENT_ENCHANT_ITEM 1548u
#define HYBRID_EVENT_BREW 1549u
#define HYBRID_EVENT_PREPARE_RESULT 1550u
#define HYBRID_EVENT_ENCHANT_PREPARE 1551u
#define HYBRID_EVENT_FURNACE_START_SMELT 1552u
#define HYBRID_EVENT_CAMPFIRE_START 1553u
#define HYBRID_EVENT_BREWING_START 1554u
#define HYBRID_EVENT_CAMPFIRE_COOK 1555u
#define HYBRID_EVENT_BREWING_FUEL 1556u
#define HYBRID_EVENT_INVENTORY_PICKUP_ITEM 1557u
#define HYBRID_EVENT_HOPPER_SEARCH 1558u
#define HYBRID_EVENT_CRAFTER_CRAFT 1559u
#define HYBRID_EVENT_INVENTORY_CREATIVE 1560u
#define HYBRID_EVENT_TRADE_SELECT 1561u
#define HYBRID_EVENT_PLAYER_TRADE 1562u
#define HYBRID_EVENT_VILLAGER_ACQUIRE_TRADE 1563u
#define HYBRID_EVENT_VILLAGER_REPLENISH_TRADE 1564u
#define HYBRID_EVENT_INVENTORY_SLOT_CHANGE 1565u
#define HYBRID_EVENT_ARMOR_CHANGE 1566u
#define HYBRID_EVENT_RECIPE_DISCOVER 1568u
#define HYBRID_EVENT_MENU_SELECT 1569u
#define HYBRID_EVENT_BEACON_EFFECT 1570u
#define HYBRID_EVENT_BUNDLE_SELECT 1571u
#define HYBRID_EVENT_ANVIL_DAMAGE 1572u
#define HYBRID_EVENT_LECTERN_TAKE 1573u
#define HYBRID_EVENT_LECTERN_INSERT 1574u
#define HYBRID_EVENT_LECTERN_PAGE 1575u
#define HYBRID_EVENT_CHUNK_LOAD 1793u
#define HYBRID_EVENT_CHUNK_UNLOAD 1794u
#define HYBRID_EVENT_WORLD_SAVE 1795u
#define HYBRID_EVENT_WEATHER_CHANGE 1796u
#define HYBRID_EVENT_TIME_SKIP 1797u
#define HYBRID_EVENT_PORTAL_CREATE 1798u
#define HYBRID_EVENT_WORLD_LOAD 1799u
#define HYBRID_EVENT_WORLD_UNLOAD 1800u
#define HYBRID_EVENT_WORLD_OVERLOAD 1801u
#define HYBRID_EVENT_GENERIC_GAME_EVENT 1802u
#define HYBRID_EVENT_LOOT_GENERATE 1803u
#define HYBRID_EVENT_SPAWN_CHANGE 1804u
#define HYBRID_EVENT_DIFFICULTY_CHANGE 1805u
#define HYBRID_EVENT_GAME_RULE_CHANGE 1806u
#define HYBRID_EVENT_BORDER_SIZE_CHANGE 1807u
#define HYBRID_EVENT_BORDER_SIZE_FINISH 1808u
#define HYBRID_EVENT_BORDER_CENTER_CHANGE 1809u
#define HYBRID_EVENT_LIGHTNING_STRIKE 1810u
#define HYBRID_EVENT_WORLD_PREGEN_START 1811u
#define HYBRID_EVENT_WORLD_PREGEN_FINISH 1812u
#define HYBRID_EVENT_CHUNKS_SAVED 1813u
#define HYBRID_EVENT_STRUCTURE_GENERATE 1814u
#define HYBRID_EVENT_STRUCTURES_LOCATE 1815u
#define HYBRID_EVENT_RAID_TRIGGER 2049u
#define HYBRID_EVENT_RAID_SPAWN_WAVE 2050u
#define HYBRID_EVENT_RAID_FINISH 2051u
#define HYBRID_EVENT_RAID_STOP 2052u
#define HYBRID_EVENT_BEDROCK_FORM_RESPONSE 2305u
#define HYBRID_EVENT_SERVER_MAINTENANCE 2561u
#define HYBRID_EVENT_SERVER_RESTART_SCHEDULE 2562u
#define HYBRID_EVENT_SERVER_RESTART_CANCEL 2563u
#define HYBRID_EVENT_SERVER_BACKUP_START 2564u
#define HYBRID_EVENT_SERVER_BACKUP_FINISH 2565u
#define HYBRID_EVENT_TAB_COMPLETE 312u
#define HYBRID_EVENT_PLAYER_EDIT_BOOK 313u
#define HYBRID_EVENT_PLAYER_HARVEST_BLOCK 314u
#define HYBRID_EVENT_PLAYER_ITEM_FRAME_CHANGE 315u
#define HYBRID_EVENT_COOKIE_RESPONSE 316u
#define HYBRID_EVENT_PERMISSIONS_CHANGED 317u
#define HYBRID_EVENT_PLAYER_PICK_BLOCK 318u
#define HYBRID_EVENT_PLAYER_PICK_ENTITY 319u
#define HYBRID_EVENT_ENTITIES_LOAD 1816u
#define HYBRID_EVENT_ENTITIES_UNLOAD 1817u
#define HYBRID_EVENT_SERVER_LIST_PING 2566u
#define HYBRID_EVENT_TICK_START 2567u
#define HYBRID_EVENT_TICK_END 2568u
#define HYBRID_EVENT_PLUGIN_ENABLE 2569u
#define HYBRID_EVENT_PLUGIN_DISABLE 2570u
#define HYBRID_EVENT_RESOURCES_RELOADED 2571u
#define HYBRID_EVENT_PAPER_COMMAND_REGISTERED 2572u
#define HYBRID_EVENT_PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS 323u
#define HYBRID_EVENT_PAPER_PLAYER_FLOWER_POT_MANIPULATE 324u
#define HYBRID_EVENT_FIRST_CUSTOM 65536u

/**
 * Flags of `SubscribeSpec::flags`.
 */
#define HYBRID_SUBSCRIBE_FLAG_IGNORE_CANCELLED 1u
#define HYBRID_SUBSCRIBE_FLAG_NESTED 2u
#define HYBRID_SUBSCRIBE_FLAG_CONCURRENT 4u
#define HYBRID_SUBSCRIBE_FLAG_BATCH 8u

/**
 * What a player does with an item frame (`ItemFrameChangeEvent::action`). Since 1.30.
 */
#define HYBRID_ITEM_FRAME_ACTION_PLACE 0u
#define HYBRID_ITEM_FRAME_ACTION_REMOVE 1u
#define HYBRID_ITEM_FRAME_ACTION_ROTATE 2u

/**
 * How a player's permission changed (`PermissionsEvent::change`). Since 1.30.
 */
#define HYBRID_PERMISSION_CHANGE_GRANTED 0u
#define HYBRID_PERMISSION_CHANGE_REVOKED 1u
#define HYBRID_PERMISSION_CHANGE_EXPIRED 2u

/**
 * What a player does with a bucket (`BucketEvent::action`). Since 1.3.
 */
#define HYBRID_BUCKET_ACTION_EMPTY 0u
#define HYBRID_BUCKET_ACTION_FILL 1u

/**
 * Why a login was refused (`LoginEvent::reason`).
 */
#define HYBRID_LOGIN_REASON_ALLOWED 0u
#define HYBRID_LOGIN_REASON_BANNED 1u
#define HYBRID_LOGIN_REASON_NOT_WHITELISTED 2u
#define HYBRID_LOGIN_REASON_FULL 3u
#define HYBRID_LOGIN_REASON_PLUGIN 4u
#define HYBRID_LOGIN_REASON_MAINTENANCE 5u

/**
 * What a player does (`InteractEvent::action`).
 */
#define HYBRID_INTERACT_USE_ON_BLOCK 0u
#define HYBRID_INTERACT_USE_ITEM 1u
#define HYBRID_INTERACT_LEFT_CLICK_BLOCK 2u
#define HYBRID_INTERACT_LEFT_CLICK_AIR 3u
#define HYBRID_INTERACT_PHYSICAL 4u

/**
 * Why a player is teleported (`PlayerTeleportEvent::cause`).
 */
#define HYBRID_TELEPORT_CAUSE_UNKNOWN 0u
#define HYBRID_TELEPORT_CAUSE_COMMAND 1u
#define HYBRID_TELEPORT_CAUSE_PLUGIN 2u
#define HYBRID_TELEPORT_CAUSE_ENDER_PEARL 3u
#define HYBRID_TELEPORT_CAUSE_CONSUMABLE 4u
#define HYBRID_TELEPORT_CAUSE_SPECTATE 5u
#define HYBRID_TELEPORT_CAUSE_END_GATEWAY 6u
#define HYBRID_TELEPORT_CAUSE_DISMOUNT 7u

/**
 * Resource pack statuses (`ResourcePackEvent::status`), Vanilla's action ids.
 */
#define HYBRID_RESOURCE_PACK_STATUS_SUCCESSFULLY_LOADED 0u
#define HYBRID_RESOURCE_PACK_STATUS_DECLINED 1u
#define HYBRID_RESOURCE_PACK_STATUS_FAILED_DOWNLOAD 2u
#define HYBRID_RESOURCE_PACK_STATUS_ACCEPTED 3u
#define HYBRID_RESOURCE_PACK_STATUS_DOWNLOADED 4u
#define HYBRID_RESOURCE_PACK_STATUS_INVALID_URL 5u
#define HYBRID_RESOURCE_PACK_STATUS_FAILED_RELOAD 6u
#define HYBRID_RESOURCE_PACK_STATUS_DISCARDED 7u

/**
 * What a player does with a fishing rod (`FishEvent::state`).
 */
#define HYBRID_FISH_STATE_FISHING 0u
#define HYBRID_FISH_STATE_CAUGHT_ENTITY 1u
#define HYBRID_FISH_STATE_CAUGHT_FISH 2u
#define HYBRID_FISH_STATE_IN_GROUND 3u
#define HYBRID_FISH_STATE_REEL_IN 4u

/**
 * Since 1.2. Formats of `PlayerTextEvent::text_out` beyond `text_format`, for
 * `PLAYER_CHAT` only; hosts before 1.2 ignore them.
 */
#define HYBRID_CHAT_FORMAT_CHAT_LINE 2u

/**
 * Why an entity spawns (`EntitySpawnEvent::reason`): Vanilla's `EntitySpawnReason`
 * from 1 on.
 */
#define HYBRID_SPAWN_REASON_DEFAULT 0u
#define HYBRID_SPAWN_REASON_NATURAL 1u
#define HYBRID_SPAWN_REASON_CHUNK_GENERATION 2u
#define HYBRID_SPAWN_REASON_SPAWNER 3u
#define HYBRID_SPAWN_REASON_STRUCTURE 4u
#define HYBRID_SPAWN_REASON_BREEDING 5u
#define HYBRID_SPAWN_REASON_MOB_SUMMONED 6u
#define HYBRID_SPAWN_REASON_JOCKEY 7u
#define HYBRID_SPAWN_REASON_EVENT 8u
#define HYBRID_SPAWN_REASON_CONVERSION 9u
#define HYBRID_SPAWN_REASON_REINFORCEMENT 10u
#define HYBRID_SPAWN_REASON_TRIGGERED 11u
#define HYBRID_SPAWN_REASON_BUCKET 12u
#define HYBRID_SPAWN_REASON_SPAWN_ITEM_USE 13u
#define HYBRID_SPAWN_REASON_COMMAND 14u
#define HYBRID_SPAWN_REASON_DISPENSER 15u
#define HYBRID_SPAWN_REASON_PATROL 16u
#define HYBRID_SPAWN_REASON_TRIAL_SPAWNER 17u
#define HYBRID_SPAWN_REASON_DIMENSION_TRAVEL 18u
#define HYBRID_SPAWN_REASON_PLUGIN 19u

/**
 * Why a mob changes its target (`EntityTargetEvent::reason`).
 */
#define HYBRID_TARGET_REASON_UNKNOWN 0u
#define HYBRID_TARGET_REASON_CLOSEST_PLAYER 1u
#define HYBRID_TARGET_REASON_CLOSEST_ENTITY 2u
#define HYBRID_TARGET_REASON_RETALIATE 3u
#define HYBRID_TARGET_REASON_OWNER 4u
#define HYBRID_TARGET_REASON_DEFEND_VILLAGE 5u
#define HYBRID_TARGET_REASON_FORGET 6u
#define HYBRID_TARGET_REASON_ANGER 7u
#define HYBRID_TARGET_REASON_PLUGIN 8u

/**
 * Portals (`PortalEvent::portal`).
 */
#define HYBRID_PORTAL_KIND_NETHER 0u
#define HYBRID_PORTAL_KIND_END 1u
#define HYBRID_PORTAL_KIND_END_GATEWAY 2u

/**
 * Why an entity turns into another (`TransformEvent::reason`).
 */
#define HYBRID_TRANSFORM_REASON_UNKNOWN 0u
#define HYBRID_TRANSFORM_REASON_CURED 1u
#define HYBRID_TRANSFORM_REASON_INFECTION 2u
#define HYBRID_TRANSFORM_REASON_DROWNED 3u
#define HYBRID_TRANSFORM_REASON_FROZEN 4u
#define HYBRID_TRANSFORM_REASON_LIGHTNING 5u
#define HYBRID_TRANSFORM_REASON_PIGLIN_ZOMBIFIED 6u
#define HYBRID_TRANSFORM_REASON_SHEARED 7u
#define HYBRID_TRANSFORM_REASON_SPLIT 8u
#define HYBRID_TRANSFORM_REASON_METAMORPHOSIS 9u

/**
 * What `AttributeChangeEvent::change` changes.
 */
#define HYBRID_ATTRIBUTE_CHANGE_BASE 0u
#define HYBRID_ATTRIBUTE_CHANGE_MODIFIER_ADD 1u
#define HYBRID_ATTRIBUTE_CHANGE_MODIFIER_REMOVE 2u

/**
 * Why a living entity regains health (`RegainHealthEvent::reason`).
 */
#define HYBRID_REGAIN_REASON_REGEN 0u
#define HYBRID_REGAIN_REASON_SATIATED 1u
#define HYBRID_REGAIN_REASON_EATING 2u
#define HYBRID_REGAIN_REASON_ENDER_CRYSTAL 3u
#define HYBRID_REGAIN_REASON_MAGIC 4u
#define HYBRID_REGAIN_REASON_MAGIC_REGEN 5u
#define HYBRID_REGAIN_REASON_WITHER_SPAWN 6u
#define HYBRID_REGAIN_REASON_WITHER 7u
#define HYBRID_REGAIN_REASON_CUSTOM 8u

/**
 * What sets an entity on fire (`CombustEvent::cause`).
 */
#define HYBRID_COMBUST_CAUSE_OTHER 0u
#define HYBRID_COMBUST_CAUSE_ENTITY 1u
#define HYBRID_COMBUST_CAUSE_BLOCK 2u

/**
 * Since 1.4. What makes a player exhausted (`ExhaustionEvent::reason`).
 */
#define HYBRID_EXHAUSTION_REASON_UNKNOWN 0u
#define HYBRID_EXHAUSTION_REASON_BLOCK_MINED 1u
#define HYBRID_EXHAUSTION_REASON_HUNGER_EFFECT 2u
#define HYBRID_EXHAUSTION_REASON_DAMAGED 3u
#define HYBRID_EXHAUSTION_REASON_ATTACK 4u
#define HYBRID_EXHAUSTION_REASON_JUMP_SPRINT 5u
#define HYBRID_EXHAUSTION_REASON_JUMP 6u
#define HYBRID_EXHAUSTION_REASON_SWIM 7u
#define HYBRID_EXHAUSTION_REASON_WALK_UNDERWATER 8u
#define HYBRID_EXHAUSTION_REASON_WALK_ON_WATER 9u
#define HYBRID_EXHAUSTION_REASON_CROUCH 10u
#define HYBRID_EXHAUSTION_REASON_WALK 11u
#define HYBRID_EXHAUSTION_REASON_REGEN 12u
#define HYBRID_EXHAUSTION_REASON_SPRINT 13u

/**
 * Since 1.4. What `EntityToggleEvent::toggle` toggles.
 */
#define HYBRID_TOGGLE_KIND_GLIDE 0u
#define HYBRID_TOGGLE_KIND_SWIM 1u
#define HYBRID_TOGGLE_KIND_SIT 2u

/**
 * Since 1.4. What happens to a status effect (`PotionEffectEvent::action`).
 */
#define HYBRID_EFFECT_ACTION_ADDED 0u
#define HYBRID_EFFECT_ACTION_CHANGED 1u
#define HYBRID_EFFECT_ACTION_CLEARED 2u
#define HYBRID_EFFECT_ACTION_REMOVED 3u

/**
 * Since 1.4. Why a status effect changes (`PotionEffectEvent::cause`).
 */
#define HYBRID_EFFECT_CAUSE_UNKNOWN 0u
#define HYBRID_EFFECT_CAUSE_AREA_EFFECT_CLOUD 1u
#define HYBRID_EFFECT_CAUSE_ARROW 2u
#define HYBRID_EFFECT_CAUSE_ATTACK 3u
#define HYBRID_EFFECT_CAUSE_AXOLOTL 4u
#define HYBRID_EFFECT_CAUSE_BEACON 5u
#define HYBRID_EFFECT_CAUSE_COMMAND 6u
#define HYBRID_EFFECT_CAUSE_CONDUIT 7u
#define HYBRID_EFFECT_CAUSE_CONVERSION 8u
#define HYBRID_EFFECT_CAUSE_DEATH 9u
#define HYBRID_EFFECT_CAUSE_DOLPHIN 10u
#define HYBRID_EFFECT_CAUSE_EXPIRATION 11u
#define HYBRID_EFFECT_CAUSE_FOOD 12u
#define HYBRID_EFFECT_CAUSE_ILLUSION 13u
#define HYBRID_EFFECT_CAUSE_MILK 14u
#define HYBRID_EFFECT_CAUSE_POTION_DRINK 15u
#define HYBRID_EFFECT_CAUSE_POTION_SPLASH 16u
#define HYBRID_EFFECT_CAUSE_SPIDER_SPAWN 17u
#define HYBRID_EFFECT_CAUSE_TOTEM 18u
#define HYBRID_EFFECT_CAUSE_TURTLE_HELMET 19u
#define HYBRID_EFFECT_CAUSE_VILLAGER_TRADE 20u
#define HYBRID_EFFECT_CAUSE_WARDEN 21u
#define HYBRID_EFFECT_CAUSE_WITHER_ROSE 22u
#define HYBRID_EFFECT_CAUSE_NAUTILUS 23u
#define HYBRID_EFFECT_CAUSE_PATROL_CAPTAIN 24u
#define HYBRID_EFFECT_CAUSE_PLUGIN 25u

/**
 * Since 1.4. What an `ActionEvent` is; each names the fields it fills. The kind is
 * `GAMEPLAY_ACTION` but for `AIR_CHANGE` (`ENTITY_AIR_CHANGE`) and `ADD_TO_WORLD` /
 * `REMOVE_FROM_WORLD` (`ENTITY_WORLD_CHANGE`).
 */
#define HYBRID_GAMEPLAY_ACTION_EXPLOSION_PRIME 0u
#define HYBRID_GAMEPLAY_ACTION_ENTITY_TELEPORT 1u
#define HYBRID_GAMEPLAY_ACTION_CREEPER_POWER 2u
#define HYBRID_GAMEPLAY_ACTION_SLIME_SPLIT 3u
#define HYBRID_GAMEPLAY_ACTION_ENTER_LOVE_MODE 4u
#define HYBRID_GAMEPLAY_ACTION_SHEAR_ENTITY 5u
#define HYBRID_GAMEPLAY_ACTION_LEASH_ENTITY 6u
#define HYBRID_GAMEPLAY_ACTION_UNLEASH_ENTITY 7u
#define HYBRID_GAMEPLAY_ACTION_EXP_BOTTLE 8u
#define HYBRID_GAMEPLAY_ACTION_FIREWORK_EXPLODE 9u
#define HYBRID_GAMEPLAY_ACTION_PICKUP_EXPERIENCE 10u
#define HYBRID_GAMEPLAY_ACTION_ARMOR_CHANGE 11u
#define HYBRID_GAMEPLAY_ACTION_ITEM_COOLDOWN 12u
#define HYBRID_GAMEPLAY_ACTION_KNOCKBACK 13u
#define HYBRID_GAMEPLAY_ACTION_AIR_CHANGE 14u
#define HYBRID_GAMEPLAY_ACTION_ELYTRA_BOOST 15u
#define HYBRID_GAMEPLAY_ACTION_RIPTIDE 16u
#define HYBRID_GAMEPLAY_ACTION_BREAK_DOOR 17u
#define HYBRID_GAMEPLAY_ACTION_SHEEP_REGROW_WOOL 18u
#define HYBRID_GAMEPLAY_ACTION_BAT_TOGGLE_SLEEP 19u
#define HYBRID_GAMEPLAY_ACTION_ADD_TO_WORLD 20u
#define HYBRID_GAMEPLAY_ACTION_REMOVE_FROM_WORLD 21u
#define HYBRID_GAMEPLAY_ACTION_DRAGON_PHASE 22u
#define HYBRID_GAMEPLAY_ACTION_NAME_ENTITY 23u
#define HYBRID_GAMEPLAY_ACTION_STOP_USING_ITEM 24u
#define HYBRID_GAMEPLAY_ACTION_ENDERMAN_ESCAPE 25u
#define HYBRID_GAMEPLAY_ACTION_CREEPER_IGNITE 26u
#define HYBRID_GAMEPLAY_ACTION_EGG_HATCH 27u
#define HYBRID_GAMEPLAY_ACTION_PLAYER_JUMP 28u
#define HYBRID_GAMEPLAY_ACTION_HANGING_PLACE 29u
#define HYBRID_GAMEPLAY_ACTION_HANGING_BREAK 30u
#define HYBRID_GAMEPLAY_ACTION_ENTITY_PLACE 31u
#define HYBRID_GAMEPLAY_ACTION_ARMOR_STAND_MANIPULATE 32u
#define HYBRID_GAMEPLAY_ACTION_BUCKET_ENTITY 33u
#define HYBRID_GAMEPLAY_ACTION_OPEN_SIGN 34u
#define HYBRID_GAMEPLAY_ACTION_LINGERING_SPLASH 35u
#define HYBRID_GAMEPLAY_ACTION_ATTACK_COOLDOWN_RESET 36u
#define HYBRID_GAMEPLAY_ACTION_ENTITY_LAND 37u
#define HYBRID_GAMEPLAY_ACTION_POSE_CHANGE 38u
#define HYBRID_GAMEPLAY_ACTION_CLIENT_TICK_END 39u
#define HYBRID_GAMEPLAY_ACTION_ENTITY_MOVE 40u
#define HYBRID_GAMEPLAY_ACTION_PLAYER_CHUNK_LOAD 41u
#define HYBRID_GAMEPLAY_ACTION_PLAYER_CHUNK_UNLOAD 42u
#define HYBRID_GAMEPLAY_ACTION_ENTITY_COLLIDE 43u
#define HYBRID_GAMEPLAY_ACTION_EFFECT_TICK 44u
#define HYBRID_GAMEPLAY_ACTION_ENTITY_JUMP 45u
#define HYBRID_GAMEPLAY_ACTION_ENTITY_PATHFIND 46u
#define HYBRID_GAMEPLAY_ACTION_PLAYER_VELOCITY 47u
#define HYBRID_GAMEPLAY_ACTION_FAIL_MOVE 48u
#define HYBRID_GAMEPLAY_ACTION_ENDERMAN_ATTACK_PLAYER 49u
#define HYBRID_GAMEPLAY_ACTION_SPIN_ATTACK 50u
#define HYBRID_GAMEPLAY_ACTION_INSIDE_BLOCK 51u
#define HYBRID_GAMEPLAY_ACTION_SLIME_SWIM 52u
#define HYBRID_GAMEPLAY_ACTION_SLIME_TARGET 53u
#define HYBRID_GAMEPLAY_ACTION_SLIME_WANDER 54u
#define HYBRID_GAMEPLAY_ACTION_SLIME_CHANGE_DIRECTION 55u
#define HYBRID_GAMEPLAY_ACTION_PLAYER_NATURAL_SPAWN 56u
#define HYBRID_GAMEPLAY_ACTION_ENTITY_INTERACT 57u

/**
 * Since 1.10. Why a hanging entity breaks (`gameplay_action::HANGING_BREAK`),
 * Bukkit's `HangingBreakEvent.RemoveCause`.
 */
#define HYBRID_HANGING_CAUSE_DEFAULT 0u
#define HYBRID_HANGING_CAUSE_ENTITY 1u
#define HYBRID_HANGING_CAUSE_EXPLOSION 2u
#define HYBRID_HANGING_CAUSE_OBSTRUCTION 3u
#define HYBRID_HANGING_CAUSE_PHYSICS 4u

/**
 * Since 1.4. Why a creeper is charged (`gameplay_action::CREEPER_POWER`).
 */
#define HYBRID_POWER_CAUSE_LIGHTNING 0u
#define HYBRID_POWER_CAUSE_SET_ON 1u
#define HYBRID_POWER_CAUSE_SET_OFF 2u

/**
 * Since 1.4. Why a lead comes off (`gameplay_action::UNLEASH_ENTITY`).
 */
#define HYBRID_UNLEASH_REASON_HOLDER_GONE 0u
#define HYBRID_UNLEASH_REASON_PLAYER_UNLEASH 1u
#define HYBRID_UNLEASH_REASON_DISTANCE 2u
#define HYBRID_UNLEASH_REASON_LEASHED_GONE 3u
#define HYBRID_UNLEASH_REASON_UNKNOWN 4u

/**
 * Since 1.4. Why an entity is pushed (`gameplay_action::KNOCKBACK`).
 */
#define HYBRID_KNOCKBACK_CAUSE_DAMAGE 0u
#define HYBRID_KNOCKBACK_CAUSE_ENTITY_ATTACK 1u
#define HYBRID_KNOCKBACK_CAUSE_EXPLOSION 2u
#define HYBRID_KNOCKBACK_CAUSE_SHIELD_BLOCK 3u
#define HYBRID_KNOCKBACK_CAUSE_SWEEP_ATTACK 4u
#define HYBRID_KNOCKBACK_CAUSE_PUSH 5u
#define HYBRID_KNOCKBACK_CAUSE_UNKNOWN 6u

/**
 * Since 1.4. Why an entity leaves the world (`gameplay_action::REMOVE_FROM_WORLD`).
 */
#define HYBRID_REMOVE_CAUSE_DEATH 0u
#define HYBRID_REMOVE_CAUSE_DESPAWN 1u
#define HYBRID_REMOVE_CAUSE_DROP 2u
#define HYBRID_REMOVE_CAUSE_ENTER_BLOCK 3u
#define HYBRID_REMOVE_CAUSE_EXPLODE 4u
#define HYBRID_REMOVE_CAUSE_HIT 5u
#define HYBRID_REMOVE_CAUSE_MERGE 6u
#define HYBRID_REMOVE_CAUSE_OUT_OF_WORLD 7u
#define HYBRID_REMOVE_CAUSE_PICKUP 8u
#define HYBRID_REMOVE_CAUSE_PLAYER_QUIT 9u
#define HYBRID_REMOVE_CAUSE_PLUGIN 10u
#define HYBRID_REMOVE_CAUSE_TRANSFORMATION 11u
#define HYBRID_REMOVE_CAUSE_UNLOAD 12u
#define HYBRID_REMOVE_CAUSE_DISCARD 13u

/**
 * Since 1.4. Why an enderman teleports away (`gameplay_action::ENDERMAN_ESCAPE`).
 */
#define HYBRID_ESCAPE_REASON_RUNAWAY 0u
#define HYBRID_ESCAPE_REASON_INDIRECT 1u
#define HYBRID_ESCAPE_REASON_CRITICAL_HIT 2u
#define HYBRID_ESCAPE_REASON_STARE 3u
#define HYBRID_ESCAPE_REASON_DROWN 4u

/**
 * What set a block on fire (`IgniteEvent::cause`).
 */
#define HYBRID_IGNITE_CAUSE_UNKNOWN 0u
#define HYBRID_IGNITE_CAUSE_FLINT_AND_STEEL 1u
#define HYBRID_IGNITE_CAUSE_LAVA 2u
#define HYBRID_IGNITE_CAUSE_LIGHTNING 3u
#define HYBRID_IGNITE_CAUSE_SPREAD 4u
#define HYBRID_IGNITE_CAUSE_FIREBALL 5u
#define HYBRID_IGNITE_CAUSE_EXPLOSION 6u
#define HYBRID_IGNITE_CAUSE_ARROW 7u

/**
 * What primed TNT (`TntPrimeEvent::cause`).
 */
#define HYBRID_TNT_CAUSE_FIRE 0u
#define HYBRID_TNT_CAUSE_REDSTONE 1u
#define HYBRID_TNT_CAUSE_PLAYER 2u
#define HYBRID_TNT_CAUSE_EXPLOSION 3u
#define HYBRID_TNT_CAUSE_PROJECTILE 4u
#define HYBRID_TNT_CAUSE_BLOCK_BREAK 5u
#define HYBRID_TNT_CAUSE_DISPENSER 6u

/**
 * Why a cauldron changes (`CauldronEvent::reason`).
 */
#define HYBRID_CAULDRON_REASON_UNKNOWN 0u
#define HYBRID_CAULDRON_REASON_BUCKET_FILL 1u
#define HYBRID_CAULDRON_REASON_BUCKET_EMPTY 2u
#define HYBRID_CAULDRON_REASON_BOTTLE_FILL 3u
#define HYBRID_CAULDRON_REASON_BOTTLE_EMPTY 4u
#define HYBRID_CAULDRON_REASON_BANNER_WASH 5u
#define HYBRID_CAULDRON_REASON_ARMOR_WASH 6u
#define HYBRID_CAULDRON_REASON_SHULKER_WASH 7u
#define HYBRID_CAULDRON_REASON_EXTINGUISH 8u
#define HYBRID_CAULDRON_REASON_EVAPORATE 9u
#define HYBRID_CAULDRON_REASON_NATURAL_FILL 10u

/**
 * Click types of menus (`ClickEvent::click`), Vanilla's ids.
 */
#define HYBRID_CLICK_PICKUP 0u
#define HYBRID_CLICK_QUICK_MOVE 1u
#define HYBRID_CLICK_SWAP 2u
#define HYBRID_CLICK_CLONE 3u
#define HYBRID_CLICK_THROW 4u
#define HYBRID_CLICK_QUICK_CRAFT 5u
#define HYBRID_CLICK_PICKUP_ALL 6u

/**
 * Drag types (`DragEvent::drag`).
 */
#define HYBRID_DRAG_TYPE_SPLIT 0u
#define HYBRID_DRAG_TYPE_ONE_EACH 1u
#define HYBRID_DRAG_TYPE_CLONE 2u

/**
 * Flags of menu events.
 */
#define HYBRID_MENU_FLAG_PLUGIN 1u
#define HYBRID_MENU_FLAG_CLIENT 2u

/**
 * Recipe books, Vanilla's `RecipeBookType` ids.
 */
#define HYBRID_RECIPE_BOOK_CRAFTING 0u
#define HYBRID_RECIPE_BOOK_FURNACE 1u
#define HYBRID_RECIPE_BOOK_BLAST_FURNACE 2u
#define HYBRID_RECIPE_BOOK_SMOKER 3u

/**
 * Which container a hopper looks for (`HopperSearchEvent::flags`).
 */
#define HYBRID_HOPPER_SEARCH_DESTINATION 1u
#define HYBRID_HOPPER_SEARCH_FOUND 2u

/**
 * Special slots.
 */
#define HYBRID_SLOT_OUTSIDE -999

/**
 * Flags of `VehicleCollisionEvent::flags`.
 */
#define HYBRID_VEHICLE_COLLISION_NO_PICKUP 1u
#define HYBRID_VEHICLE_COLLISION_NO_COLLISION 2u

/**
 * What caused lightning (`LightningEvent::cause`).
 */
#define HYBRID_LIGHTNING_CAUSE_UNKNOWN 0u
#define HYBRID_LIGHTNING_CAUSE_WEATHER 1u
#define HYBRID_LIGHTNING_CAUSE_TRIDENT 2u
#define HYBRID_LIGHTNING_CAUSE_COMMAND 3u
#define HYBRID_LIGHTNING_CAUSE_TRAP 4u
#define HYBRID_LIGHTNING_CAUSE_CUSTOM 5u

/**
 * Since 1.17. Why the weather changes (`WeatherChangeEvent::cause`).
 */
#define HYBRID_WEATHER_CAUSE_NATURAL 0u
#define HYBRID_WEATHER_CAUSE_COMMAND 1u

/**
 * Since 1.17. Bits of `WeatherChangeEvent::thunder`: the thunder flag, also while it
 * does not rain.
 */
#define HYBRID_WEATHER_THUNDER_BEFORE 1u
#define HYBRID_WEATHER_THUNDER_NOW 2u

/**
 * Why a raid stopped (`RaidEvent::reason` of `RAID_STOP`).
 */
#define HYBRID_RAID_STOP_REASON_PEACE 0u
#define HYBRID_RAID_STOP_REASON_TIMEOUT 1u
#define HYBRID_RAID_STOP_REASON_FINISHED 2u
#define HYBRID_RAID_STOP_REASON_UNSPAWNABLE 3u
#define HYBRID_RAID_STOP_REASON_NOT_IN_VILLAGE 4u

/**
 * Why time skips (`TimeSkipEvent::reason`).
 */
#define HYBRID_TIME_SKIP_REASON_NIGHT_SKIP 0u
#define HYBRID_TIME_SKIP_REASON_COMMAND 1u
#define HYBRID_TIME_SKIP_REASON_CUSTOM 2u

/**
 * The keys a player holds (`InputEvent::keys`), as the client's `player_input`
 * reports them. Since 1.3.
 */
#define HYBRID_INPUT_KEY_FORWARD 1u
#define HYBRID_INPUT_KEY_BACKWARD 2u
#define HYBRID_INPUT_KEY_LEFT 4u
#define HYBRID_INPUT_KEY_RIGHT 8u
#define HYBRID_INPUT_KEY_JUMP 16u
#define HYBRID_INPUT_KEY_SNEAK 32u
#define HYBRID_INPUT_KEY_SPRINT 64u

/**
 * Who runs a server command (`ServerCommandEvent::sender`). Since 1.3.
 */
#define HYBRID_COMMAND_SENDER_CONSOLE 0u
#define HYBRID_COMMAND_SENDER_RCON 1u

/**
 * What reloaded the server's data packs (`ReloadEvent::cause`).
 */
#define HYBRID_RELOAD_CAUSE_COMMAND 0u
#define HYBRID_RELOAD_CAUSE_PLUGIN 1u

/**
 * Command node kinds (`CommandNode::kind`).
 */
#define HYBRID_NODE_LITERAL 0u
#define HYBRID_NODE_ARGUMENT 1u

/**
 * Special node indices.
 */
#define HYBRID_NODE_INDEX_ROOT 4294967295u

/**
 * Command argument types (`CommandNode::arg_type`, `CommandArg::kind`).
 */
#define HYBRID_ARG_BOOL 0u
#define HYBRID_ARG_INTEGER 1u
#define HYBRID_ARG_LONG 2u
#define HYBRID_ARG_FLOAT 3u
#define HYBRID_ARG_DOUBLE 4u
#define HYBRID_ARG_WORD 5u
#define HYBRID_ARG_STRING 6u
#define HYBRID_ARG_GREEDY_STRING 7u
#define HYBRID_ARG_PLAYER 8u
#define HYBRID_ARG_PLAYERS 9u
#define HYBRID_ARG_BLOCK_POS 10u
#define HYBRID_ARG_ENTITY 11u
#define HYBRID_ARG_ENTITIES 12u
#define HYBRID_ARG_VEC3 13u
#define HYBRID_ARG_ROTATION 14u
#define HYBRID_ARG_IDENTIFIER 15u
#define HYBRID_ARG_BLOCK_STATE 16u
#define HYBRID_ARG_ITEM_STACK 17u
#define HYBRID_ARG_COMPONENT 18u
#define HYBRID_ARG_NBT_COMPOUND 19u
#define HYBRID_ARG_GAME_MODE 20u
#define HYBRID_ARG_TIME 21u
#define HYBRID_ARG_UUID 22u

/**
 * Command senders (`Sender::kind`).
 */
#define HYBRID_SENDER_CONSOLE 0u
#define HYBRID_SENDER_PLAYER 1u
#define HYBRID_SENDER_COMMAND_BLOCK 2u
#define HYBRID_SENDER_ENTITY 3u

/**
 * Answers of a permission provider and of `has_permission`.
 */
#define HYBRID_PERMISSION_DENY 0u
#define HYBRID_PERMISSION_ALLOW 1u
#define HYBRID_PERMISSION_UNDEFINED 2u

/**
 * Flags of `CommandSpec::flags`. Since 1.4.
 */
#define HYBRID_COMMAND_FLAG_ASYNC_SUGGEST 1u

/**
 * Who has a registered permission node when no provider decides.
 */
#define HYBRID_PERMISSION_DEFAULT_FALSE 0u
#define HYBRID_PERMISSION_DEFAULT_TRUE 1u
#define HYBRID_PERMISSION_DEFAULT_OP 2u
#define HYBRID_PERMISSION_DEFAULT_NOT_OP 3u

/**
 * Sound categories (`SoundSpec::source`, `stop_sound`), as `/playsound`'s sources.
 */
#define HYBRID_SOUND_SOURCE_MASTER 0u
#define HYBRID_SOUND_SOURCE_MUSIC 1u
#define HYBRID_SOUND_SOURCE_RECORD 2u
#define HYBRID_SOUND_SOURCE_WEATHER 3u
#define HYBRID_SOUND_SOURCE_BLOCK 4u
#define HYBRID_SOUND_SOURCE_HOSTILE 5u
#define HYBRID_SOUND_SOURCE_NEUTRAL 6u
#define HYBRID_SOUND_SOURCE_PLAYER 7u
#define HYBRID_SOUND_SOURCE_AMBIENT 8u
#define HYBRID_SOUND_SOURCE_VOICE 9u
#define HYBRID_SOUND_SOURCE_UI 10u
#define HYBRID_SOUND_SOURCE_ANY 4294967295u

/**
 * Bits of `PlayerState::flags`.
 */
#define HYBRID_PLAYER_FLAG_ON_GROUND 1u
#define HYBRID_PLAYER_FLAG_SPRINTING 2u
#define HYBRID_PLAYER_FLAG_SNEAKING 4u
#define HYBRID_PLAYER_FLAG_SWIMMING 8u
#define HYBRID_PLAYER_FLAG_FALL_FLYING 16u
#define HYBRID_PLAYER_FLAG_PASSENGER 32u
#define HYBRID_PLAYER_FLAG_DETAILED 65536u
#define HYBRID_PLAYER_FLAG_FLYING 131072u
#define HYBRID_PLAYER_FLAG_AWAITING_TELEPORT 262144u
#define HYBRID_PLAYER_FLAG_CLIENT_LOADED 524288u

/**
 * Bits of `PlayerState::input`: the keys of the client's last `player_input`.
 */
#define HYBRID_INPUT_KEY_FORWARD 1u
#define HYBRID_INPUT_KEY_BACKWARD 2u
#define HYBRID_INPUT_KEY_LEFT 4u
#define HYBRID_INPUT_KEY_RIGHT 8u
#define HYBRID_INPUT_KEY_JUMP 16u
#define HYBRID_INPUT_KEY_SHIFT 32u
#define HYBRID_INPUT_KEY_SPRINT 64u

/**
 * The edition of a player's client (`ClientInfo::edition`).
 */
#define HYBRID_CLIENT_EDITION_JAVA 0u
#define HYBRID_CLIENT_EDITION_BEDROCK 1u

/**
 * Bits of `ClientInfo::flags`.
 */
#define HYBRID_CLIENT_FLAG_TRANSLATED 1u
#define HYBRID_CLIENT_FLAG_VIRTUAL 2u

/**
 * The input mode of a Bedrock client (`ClientInfo::input_mode`).
 */
#define HYBRID_INPUT_MODE_UNKNOWN 0u
#define HYBRID_INPUT_MODE_MOUSE 1u
#define HYBRID_INPUT_MODE_TOUCH 2u
#define HYBRID_INPUT_MODE_GAMEPAD 3u
#define HYBRID_INPUT_MODE_MOTION_CONTROLLER 4u

/**
 * Since 1.9. Bits of `PlayerPosition::flags`.
 */
#define HYBRID_POSITION_FLAG_ALIVE 1u
#define HYBRID_POSITION_FLAG_SPECTATOR 2u

/**
 * Since 1.20. Bits of `PlayerSnapshot::flags`.
 */
#define HYBRID_SNAPSHOT_FLAG_ONLINE 1u
#define HYBRID_SNAPSHOT_FLAG_VALID 2u
#define HYBRID_SNAPSHOT_FLAG_ALIVE 4u
#define HYBRID_SNAPSHOT_FLAG_SPECTATOR 8u
#define HYBRID_SNAPSHOT_FLAG_SNEAKING 16u
#define HYBRID_SNAPSHOT_FLAG_SPRINTING 32u
#define HYBRID_SNAPSHOT_FLAG_GLIDING 64u
#define HYBRID_SNAPSHOT_FLAG_SWIMMING 128u
#define HYBRID_SNAPSHOT_FLAG_FLYING 256u
#define HYBRID_SNAPSHOT_FLAG_MAY_FLY 512u
#define HYBRID_SNAPSHOT_FLAG_ON_GROUND 1024u

/**
 * Since 1.4. Bits of `SignSpec::flags`.
 */
#define HYBRID_SIGN_FLAG_GLOWING 1u
#define HYBRID_SIGN_FLAG_HANGING 2u

/**
 * Since 1.4. Equipment slots (`EquipmentItem::slot`), as `EquipmentSlot` numbers
 * them.
 */
#define HYBRID_EQUIPMENT_SLOT_MAINHAND 0u
#define HYBRID_EQUIPMENT_SLOT_OFFHAND 1u
#define HYBRID_EQUIPMENT_SLOT_FEET 2u
#define HYBRID_EQUIPMENT_SLOT_LEGS 3u
#define HYBRID_EQUIPMENT_SLOT_CHEST 4u
#define HYBRID_EQUIPMENT_SLOT_HEAD 5u
#define HYBRID_EQUIPMENT_SLOT_BODY 6u
#define HYBRID_EQUIPMENT_SLOT_SADDLE 7u

/**
 * Scoreboard display slots, Vanilla's `DisplaySlot` ids; the team sidebars follow as
 * `SIDEBAR_TEAM_BLACK + colour index`.
 */
#define HYBRID_DISPLAY_SLOT_LIST 0u
#define HYBRID_DISPLAY_SLOT_SIDEBAR 1u
#define HYBRID_DISPLAY_SLOT_BELOW_NAME 2u
#define HYBRID_DISPLAY_SLOT_SIDEBAR_TEAM_BLACK 3u

/**
 * How an objective shows its scores (`RenderType`). Since 1.1.
 */
#define HYBRID_RENDER_TYPE_INTEGER 0u
#define HYBRID_RENDER_TYPE_HEARTS 1u

/**
 * A number format (`NumberFormat`) and what its value is. Since 1.1.
 */
#define HYBRID_NUMBER_FORMAT_NONE 0u
#define HYBRID_NUMBER_FORMAT_BLANK 1u
#define HYBRID_NUMBER_FORMAT_STYLED 2u
#define HYBRID_NUMBER_FORMAT_FIXED 3u

/**
 * Team options (`team_set`), as `/team modify` names them.
 */
#define HYBRID_TEAM_OPTION_DISPLAY_NAME 0u
#define HYBRID_TEAM_OPTION_COLOR 1u
#define HYBRID_TEAM_OPTION_PREFIX 2u
#define HYBRID_TEAM_OPTION_SUFFIX 3u
#define HYBRID_TEAM_OPTION_FRIENDLY_FIRE 4u
#define HYBRID_TEAM_OPTION_SEE_FRIENDLY_INVISIBLES 5u
#define HYBRID_TEAM_OPTION_NAMETAG_VISIBILITY 6u
#define HYBRID_TEAM_OPTION_DEATH_MESSAGE_VISIBILITY 7u
#define HYBRID_TEAM_OPTION_COLLISION_RULE 8u

/**
 * Boss bar colours.
 */
#define HYBRID_BOSSBAR_COLOR_PINK 0u
#define HYBRID_BOSSBAR_COLOR_BLUE 1u
#define HYBRID_BOSSBAR_COLOR_RED 2u
#define HYBRID_BOSSBAR_COLOR_GREEN 3u
#define HYBRID_BOSSBAR_COLOR_YELLOW 4u
#define HYBRID_BOSSBAR_COLOR_PURPLE 5u
#define HYBRID_BOSSBAR_COLOR_WHITE 6u

/**
 * Boss bar styles.
 */
#define HYBRID_BOSSBAR_STYLE_PROGRESS 0u
#define HYBRID_BOSSBAR_STYLE_NOTCHED_6 1u
#define HYBRID_BOSSBAR_STYLE_NOTCHED_10 2u
#define HYBRID_BOSSBAR_STYLE_NOTCHED_12 3u
#define HYBRID_BOSSBAR_STYLE_NOTCHED_20 4u

/**
 * Flags of an entity's boss bar (`EntityBarState::flags`). Since 1.1.
 */
#define HYBRID_BOSSBAR_FLAG_DARKEN_SCREEN 1u
#define HYBRID_BOSSBAR_FLAG_PLAY_MUSIC 2u
#define HYBRID_BOSSBAR_FLAG_CREATE_FOG 4u

/**
 * Since 1.1. Bits of `tick_state`.
 */
#define HYBRID_TICK_FLAG_FROZEN 1u
#define HYBRID_TICK_FLAG_SPRINTING 2u
#define HYBRID_TICK_FLAG_STEPPING 4u
#define HYBRID_TICK_FLAG_PAUSED 8u
#define HYBRID_TICK_FLAG_PROXY_ENABLED 16u

/**
 * The server's access lists (`access_set`, `access_get`).
 */
#define HYBRID_ACCESS_LIST_OPERATOR 0u
#define HYBRID_ACCESS_LIST_WHITELIST 1u
#define HYBRID_ACCESS_LIST_BAN 2u
#define HYBRID_ACCESS_LIST_IP_BAN 3u
#define HYBRID_ACCESS_LIST_WHITELIST_ON 4u

/**
 * Properties of entities for `get` and `set` (players too; the `PLAYER_*` ones only
 * players). Flags are `value_tag::BOOL`, counts `value_tag::INT`, the others
 * `value_tag::FLOAT` unless they say otherwise; `set` converts numbers.
 */
#define HYBRID_PROP_HEALTH 1u
#define HYBRID_PROP_MAX_HEALTH 2u
#define HYBRID_PROP_ABSORPTION 3u
#define HYBRID_PROP_FIRE_TICKS 4u
#define HYBRID_PROP_FREEZE_TICKS 5u
#define HYBRID_PROP_AIR 6u
#define HYBRID_PROP_FALL_DISTANCE 7u
#define HYBRID_PROP_NO_GRAVITY 8u
#define HYBRID_PROP_SILENT 9u
#define HYBRID_PROP_GLOWING 10u
#define HYBRID_PROP_INVULNERABLE 11u
#define HYBRID_PROP_NO_AI 12u
#define HYBRID_PROP_PERSISTENT 13u
#define HYBRID_PROP_CUSTOM_NAME_VISIBLE 14u
#define HYBRID_PROP_INVISIBLE 15u
#define HYBRID_PROP_ON_GROUND 16u
#define HYBRID_PROP_AGE 17u
#define HYBRID_PROP_TICKS_LIVED 18u
#define HYBRID_PROP_PORTAL_COOLDOWN 19u
#define HYBRID_PROP_SNEAKING 20u
#define HYBRID_PROP_SPRINTING 21u
#define HYBRID_PROP_NETWORK_ID 22u
#define HYBRID_PROP_WIDTH 23u
#define HYBRID_PROP_HEIGHT 24u
#define HYBRID_PROP_YAW 25u
#define HYBRID_PROP_PITCH 26u
#define HYBRID_PROP_HEAD_YAW 27u
#define HYBRID_PROP_BODY_YAW 28u
#define HYBRID_PROP_POSE 29u
#define HYBRID_PROP_NPC_AI 30u
#define HYBRID_PROP_NAVIGATING 31u
#define HYBRID_PROP_JUMP 32u
#define HYBRID_PROP_NPC_LISTED 33u
#define HYBRID_PROP_ITEM_USE_HAND 34u
#define HYBRID_PROP_ITEM_USE_REMAINING 35u
#define HYBRID_PROP_ITEM_USE_START 36u
#define HYBRID_PROP_ITEM_USE_END 37u
#define HYBRID_PROP_NO_DAMAGE_TICKS 38u
#define HYBRID_PROP_LAST_DAMAGE 39u
#define HYBRID_PROP_MAX_NO_DAMAGE_TICKS 40u
#define HYBRID_PROP_VISIBLE_BY_DEFAULT 41u
#define HYBRID_PROP_READY_TO_SHEAR 42u
#define HYBRID_PROP_GLIDING 43u
#define HYBRID_PROP_SWIMMING 44u
#define HYBRID_PROP_TAMED 45u
#define HYBRID_PROP_PLAYING_DEAD 46u
#define HYBRID_PROP_SPELL 47u
#define HYBRID_PROP_SHIVERING 48u
#define HYBRID_PROP_CHARGING 49u
#define HYBRID_PROP_ANGER_END 50u
#define HYBRID_PROP_COLLIDABLE 51u
#define HYBRID_PROP_AWARE 52u
#define HYBRID_PROP_INCENDIARY 53u
#define HYBRID_PROP_MAX_AIR 54u
#define HYBRID_PROP_MAX_DOMESTICATION 55u
#define HYBRID_PROP_MOB_PICKUP 56u
#define HYBRID_PROP_ARMOR_STAND_TICKS 57u
#define HYBRID_PROP_ARMOR_STAND_MOVES 58u
#define HYBRID_PROP_MINECART_MAX_SPEED 59u
#define HYBRID_PROP_MINECART_SLOW_WHEN_EMPTY 60u
#define HYBRID_PROP_SAVED 61u
#define HYBRID_PROP_PLAYER_FOOD 64u
#define HYBRID_PROP_PLAYER_SATURATION 65u
#define HYBRID_PROP_PLAYER_EXHAUSTION 66u
#define HYBRID_PROP_PLAYER_XP_LEVEL 67u
#define HYBRID_PROP_PLAYER_XP_PROGRESS 68u
#define HYBRID_PROP_PLAYER_XP_TOTAL 69u
#define HYBRID_PROP_PLAYER_GAME_MODE 70u
#define HYBRID_PROP_PLAYER_FLYING 71u
#define HYBRID_PROP_PLAYER_MAY_FLY 72u
#define HYBRID_PROP_PLAYER_FLY_SPEED 73u
#define HYBRID_PROP_PLAYER_WALK_SPEED 74u
#define HYBRID_PROP_PLAYER_SELECTED_SLOT 75u
#define HYBRID_PROP_PLAYER_SLEEPING_IGNORED 76u
#define HYBRID_PROP_PLAYER_TIME 77u
#define HYBRID_PROP_PLAYER_TIME_FIXED 78u
#define HYBRID_PROP_PLAYER_WEATHER 79u
#define HYBRID_PROP_PLAYER_SATURATED_REGEN_RATE 80u
#define HYBRID_PROP_PLAYER_UNSATURATED_REGEN_RATE 81u
#define HYBRID_PROP_PLAYER_STARVATION_RATE 82u
#define HYBRID_PROP_MINECART_DERAILED_X 96u
#define HYBRID_PROP_MINECART_DERAILED_Y 97u
#define HYBRID_PROP_MINECART_DERAILED_Z 98u
#define HYBRID_PROP_MINECART_FLYING_X 99u
#define HYBRID_PROP_MINECART_FLYING_Y 100u
#define HYBRID_PROP_MINECART_FLYING_Z 101u
#define HYBRID_PROP_HOOK_STATE 128u
#define HYBRID_PROP_HOOK_OPEN_WATER 129u
#define HYBRID_PROP_HOOK_HOOKED 130u
#define HYBRID_PROP_HOOK_LURE_TIME 131u
#define HYBRID_PROP_HOOK_BITE_TIME 132u
#define HYBRID_PROP_EYE_TARGET 133u
#define HYBRID_PROP_EYE_SIGNAL_TO 134u
#define HYBRID_PROP_EYE_LIFE 135u
#define HYBRID_PROP_EYE_DROP 136u
#define HYBRID_PROP_BOAT_STATUS 137u
#define HYBRID_PROP_SPAWN_REASON 150u
#define HYBRID_PROP_ORIGIN 151u
#define HYBRID_PROP_ORIGIN_WORLD 152u
#define HYBRID_PROP_NO_PHYSICS 153u
#define HYBRID_PROP_DEFAULT_GRAVITY 154u
#define HYBRID_PROP_JUMPING 155u
#define HYBRID_PROP_RIPTIDING 156u
#define HYBRID_PROP_NO_ACTION_TICKS 157u
#define HYBRID_PROP_AGGRESSIVE 158u
#define HYBRID_PROP_KILLER 159u
#define HYBRID_PROP_HEAD_ROT_SPEED 160u
#define HYBRID_PROP_MAX_HEAD_PITCH 161u
#define HYBRID_PROP_PANDA_EATING 162u
#define HYBRID_PROP_PANDA_ON_BACK 163u
#define HYBRID_PROP_PANDA_ROLLING 164u
#define HYBRID_PROP_PANDA_SNEEZING 165u
#define HYBRID_PROP_PANDA_SCARED 166u
#define HYBRID_PROP_ENDERMAN_SCREAMING 167u
#define HYBRID_PROP_ENDERMAN_STARED_AT 168u
#define HYBRID_PROP_CAMEL_DASHING 169u
#define HYBRID_PROP_DANCING 170u
#define HYBRID_PROP_DANCE_TICKS 171u
#define HYBRID_PROP_ALLAY_JUKEBOX 172u
#define HYBRID_PROP_HOOK_MIN_WAIT 173u
#define HYBRID_PROP_HOOK_MAX_WAIT 174u
#define HYBRID_PROP_HOOK_MIN_LURE_ANGLE 175u
#define HYBRID_PROP_HOOK_MAX_LURE_ANGLE 176u
#define HYBRID_PROP_HOOK_APPLY_LURE 177u
#define HYBRID_PROP_LIGHTNING_CAUSE 178u
#define HYBRID_PROP_VEHICLE_DAMAGE 179u
#define HYBRID_PROP_PLAYER_EXP_COOLDOWN 180u
#define HYBRID_PROP_PLAYER_IDLE_MILLIS 181u
#define HYBRID_PROP_PLAYER_TRANSFERRED 182u
#define HYBRID_PROP_PLAYER_DEATH_SCORE 183u
#define HYBRID_PROP_PLAYER_FLYING_FALL_DAMAGE 184u
#define HYBRID_PROP_PLAYER_VIEW_DISTANCE 185u
#define HYBRID_PROP_PLAYER_SIMULATION_DISTANCE 186u
#define HYBRID_PROP_PLAYER_FISHING 187u
#define HYBRID_PROP_DRAGON_PODIUM 188u
#define HYBRID_PROP_TRADING_PLAYER 189u
#define HYBRID_PROP_CAN_EXPLODE 190u
#define HYBRID_PROP_POSE_FIXED 191u
#define HYBRID_PROP_HOOK_MIN_LURE_TIME 192u
#define HYBRID_PROP_HOOK_MAX_LURE_TIME 193u
#define HYBRID_PROP_ARROWS_IN_BODY 194u
#define HYBRID_PROP_ARROW_REMOVE_TIME 195u
#define HYBRID_PROP_STINGERS_IN_BODY 196u
#define HYBRID_PROP_STINGER_REMOVE_TIME 197u
#define HYBRID_PROP_FREEZE_LOCKED 198u
#define HYBRID_PROP_AIR_DRAG 199u
#define HYBRID_PROP_BOOST_TICKS 200u
#define HYBRID_PROP_CURRENT_BOOST_TICKS 201u
#define HYBRID_PROP_DESPAWN_IN_PEACEFUL 202u
#define HYBRID_PROP_DESPAWNS_IN_PEACEFUL 203u
#define HYBRID_PROP_BURNS_IN_DAY 204u
#define HYBRID_PROP_MOVE_SIDEWAYS 205u
#define HYBRID_PROP_MOVE_UPWARDS 206u
#define HYBRID_PROP_MOVE_FORWARDS 207u
#define HYBRID_PROP_PLAYER_AFFECTS_SPAWNING 208u
#define HYBRID_PROP_FRICTION_STATE 209u
#define HYBRID_PROP_PLAYER_ENCHANTMENT_SEED 210u
#define HYBRID_PROP_PLAYER_SEEN_CREDITS 211u
#define HYBRID_PROP_PLAYER_WARDEN_LEVEL 212u
#define HYBRID_PROP_PLAYER_WARDEN_COOLDOWN 213u
#define HYBRID_PROP_PLAYER_WARDEN_SINCE_WARNING 214u
#define HYBRID_PROP_COMBAT_IN 215u
#define HYBRID_PROP_COMBAT_TAKING_DAMAGE 216u
#define HYBRID_PROP_COMBAT_DURATION 217u
#define HYBRID_PROP_COMBAT_LAST_DAMAGE_TIME 218u
#define HYBRID_PROP_FOX_INTERESTED 219u
#define HYBRID_PROP_FOX_LEAPING 220u
#define HYBRID_PROP_FOX_FACEPLANTED 221u
#define HYBRID_PROP_FOX_DEFENDING 222u
#define HYBRID_PROP_PANDA_UNHAPPY_TICKS 223u
#define HYBRID_PROP_PANDA_SNEEZE_TICKS 224u
#define HYBRID_PROP_PANDA_EAT_TICKS 225u
#define HYBRID_PROP_CAT_LYING 226u
#define HYBRID_PROP_CAT_HEAD_UP 227u
#define HYBRID_PROP_WOLF_INTERESTED 228u
#define HYBRID_PROP_WOLF_WET 229u
#define HYBRID_PROP_POLAR_BEAR_STANDING 230u
#define HYBRID_PROP_LLAMA_CARAVAN_HEAD 231u
#define HYBRID_PROP_LLAMA_CARAVAN_TAIL 232u
#define HYBRID_PROP_WITCH_DRINKING 233u
#define HYBRID_PROP_WITCH_POTION_TICKS 234u
#define HYBRID_PROP_WOLOLO_TARGET 235u
#define HYBRID_PROP_RAIDER_CELEBRATING 236u
#define HYBRID_PROP_RAIDER_TICKS_OUTSIDE_RAID 237u
#define HYBRID_PROP_CHARGING_CROSSBOW 238u
#define HYBRID_PROP_BEE_ROLLING 239u
#define HYBRID_PROP_BEE_TIME_SINCE_STING 240u
#define HYBRID_PROP_DOLPHIN_TREASURE 241u
#define HYBRID_PROP_TURTLE_GOING_HOME 242u
#define HYBRID_PROP_TURTLE_LAYING_EGG 243u
#define HYBRID_PROP_BAT_TARGET 244u
#define HYBRID_PROP_SNIFFER_STATE 245u
#define HYBRID_PROP_FROG_TONGUE_TARGET 246u
#define HYBRID_PROP_CREEPER_SWELL 247u
#define HYBRID_PROP_GUARDIAN_MOVING 248u
#define HYBRID_PROP_GUARDIAN_BEAM_TARGET 249u
#define HYBRID_PROP_WITHER_TARGET_CENTER 250u
#define HYBRID_PROP_WITHER_TARGET_LEFT 251u
#define HYBRID_PROP_WITHER_TARGET_RIGHT 252u
#define HYBRID_PROP_HORSE_EATING 253u
#define HYBRID_PROP_HORSE_REARING 254u
#define HYBRID_PROP_COPPER_GOLEM_STATE 255u
#define HYBRID_PROP_CREAKING_ACTIVE 256u
#define HYBRID_PROP_FISH_SCHOOL_LEADER 257u
#define HYBRID_PROP_FISH_SCHOOL_SIZE 258u
#define HYBRID_PROP_FISH_MAX_SCHOOL_SIZE 259u
#define HYBRID_PROP_TRIDENT_LOYALTY 260u
#define HYBRID_PROP_TRIDENT_GLINT 261u
#define HYBRID_PROP_LIGHTNING_FLASHES 262u
#define HYBRID_PROP_LIGHTNING_LIFE 263u
#define HYBRID_PROP_LIGHTNING_VISUAL_ONLY 264u
#define HYBRID_PROP_FIREWORK_ATTACHED 265u
#define HYBRID_PROP_DRAGON_DEATH_TICKS 266u
#define HYBRID_PROP_VEX_OWNER 267u
#define HYBRID_PROP_HOOK_MAX_DISTANCE 268u
#define HYBRID_PROP_HOOK_RAIN_INFLUENCED 269u
#define HYBRID_PROP_HOOK_SKY_INFLUENCED 270u
#define HYBRID_PROP_GUARDIAN_LASER_TICKS 271u
#define HYBRID_PROP_PHANTOM_SPAWNER 272u
#define HYBRID_PROP_SKELETON_POWDER_SNOW_TICKS 273u
#define HYBRID_PROP_SULFUR_CUBE_FUSE 274u
#define HYBRID_PROP_TRADER_DRINKS_MILK 275u
#define HYBRID_PROP_TRADER_DRINKS_POTION 276u
#define HYBRID_PROP_WITHER_PORTALS 277u
#define HYBRID_PROP_BEE_ROLLING_OVERRIDE 278u
#define HYBRID_PROP_CUBE_WANDER 279u
#define HYBRID_PROP_FALLING_BLOCK_AUTO_EXPIRE 280u
#define HYBRID_PROP_XP_ORB_REASON 281u
#define HYBRID_PROP_XP_ORB_SOURCE 282u
#define HYBRID_PROP_XP_ORB_TRIGGER 283u
#define HYBRID_PROP_SNIFFER_CAN_DIG 284u
#define HYBRID_PROP_HURT_DIRECTION 285u
#define HYBRID_PROP_CLEAR_POTION_COLOR 286u
#define HYBRID_PROP_CLEAR_BASE_POTION 287u
#define HYBRID_PROP_FORGET_MEMORY 288u
#define HYBRID_PROP_CREEPER_IGNITER 289u

/**
 * Since 1.13. Why an experience orb was added (`prop::XP_ORB_REASON`; Paper's
 * `ExperienceOrb.SpawnReason`).
 */
#define HYBRID_XP_ORB_REASON_UNKNOWN 0u
#define HYBRID_XP_ORB_REASON_PLAYER_DEATH 1u
#define HYBRID_XP_ORB_REASON_ENTITY_DEATH 2u
#define HYBRID_XP_ORB_REASON_FURNACE 3u
#define HYBRID_XP_ORB_REASON_BREED 4u
#define HYBRID_XP_ORB_REASON_VILLAGER_TRADE 5u
#define HYBRID_XP_ORB_REASON_FISHING 6u
#define HYBRID_XP_ORB_REASON_BLOCK_BREAK 7u
#define HYBRID_XP_ORB_REASON_EXP_BOTTLE 8u
#define HYBRID_XP_ORB_REASON_GRINDSTONE 9u

/**
 * How `prop::ITEM_USE_END` ends an item use.
 */
#define HYBRID_ITEM_USE_END_STOP 0u
#define HYBRID_ITEM_USE_END_RELEASE 1u
#define HYBRID_ITEM_USE_END_COMPLETE 2u

/**
 * Since 1.2. Actions of `Entities::act`: what entities do that no property or data
 * merge gives. Each says what it takes from `ActionSpec` and what it writes.
 */
#define HYBRID_ENTITY_ACTION_CREEPER_EXPLODE 1u
#define HYBRID_ENTITY_ACTION_SHEAR 2u
#define HYBRID_ENTITY_ACTION_GOAT_RAM 3u
#define HYBRID_ENTITY_ACTION_VILLAGER_RESTOCK 4u
#define HYBRID_ENTITY_ACTION_VILLAGER_UPDATE_DEMAND 5u
#define HYBRID_ENTITY_ACTION_VILLAGER_INCREASE_LEVEL 6u
#define HYBRID_ENTITY_ACTION_VILLAGER_ADD_TRADES 7u
#define HYBRID_ENTITY_ACTION_VILLAGER_SHAKE_HEAD 8u
#define HYBRID_ENTITY_ACTION_VILLAGER_WAKE_UP 9u
#define HYBRID_ENTITY_ACTION_VILLAGER_SLEEP 10u
#define HYBRID_ENTITY_ACTION_VILLAGER_ZOMBIFY 11u
#define HYBRID_ENTITY_ACTION_COLLIDABLE_EXEMPT 12u
#define HYBRID_ENTITY_ACTION_LEASH 32u
#define HYBRID_ENTITY_ACTION_PLAYER_SLEEP 33u
#define HYBRID_ENTITY_ACTION_PLAYER_WAKE_UP 34u
#define HYBRID_ENTITY_ACTION_HOOK_PULL 35u
#define HYBRID_ENTITY_ACTION_DRAGON_PART 36u
#define HYBRID_ENTITY_ACTION_WARDEN_DISTURB 40u
#define HYBRID_ENTITY_ACTION_ENDERMAN_TELEPORT 41u
#define HYBRID_ENTITY_ACTION_ENDERMAN_TELEPORT_TOWARDS 42u
#define HYBRID_ENTITY_ACTION_EXPLODE 43u
#define HYBRID_ENTITY_ACTION_RANGED_ATTACK 44u
#define HYBRID_ENTITY_ACTION_SHOULDER 45u
#define HYBRID_ENTITY_ACTION_SET_SHOULDER 46u
#define HYBRID_ENTITY_ACTION_RELEASE_SHOULDER 47u
#define HYBRID_ENTITY_ACTION_BREAK_BLOCK 48u
#define HYBRID_ENTITY_ACTION_SET_LAST_DEATH 49u
#define HYBRID_ENTITY_ACTION_FIREWORK_ATTACH 50u
#define HYBRID_ENTITY_ACTION_ALLAY_DUPLICATE 51u
#define HYBRID_ENTITY_ACTION_HANGING_REFRESH 52u
#define HYBRID_ENTITY_ACTION_CAN_USE_SLOT 53u
#define HYBRID_ENTITY_ACTION_PLAYER_ATTACK 54u
#define HYBRID_ENTITY_ACTION_RESET_ATTACK_STRENGTH 55u
#define HYBRID_ENTITY_ACTION_RESET_FLYING_TICKS 56u
#define HYBRID_ENTITY_ACTION_WARDEN_WARN 57u
#define HYBRID_ENTITY_ACTION_RIPTIDE 58u
#define HYBRID_ENTITY_ACTION_XP_REWARD 59u
#define HYBRID_ENTITY_ACTION_IN_DAYLIGHT 60u
#define HYBRID_ENTITY_ACTION_COMBAT_RESET 61u
#define HYBRID_ENTITY_ACTION_COMBAT_SET_ENTRIES 62u
#define HYBRID_ENTITY_ACTION_COMBAT_SIGNIFICANT_FALL 63u
#define HYBRID_ENTITY_ACTION_SET_POST_EFFECTS 64u
#define HYBRID_ENTITY_ACTION_ARMADILLO_ROLL_UP 65u
#define HYBRID_ENTITY_ACTION_ARMADILLO_ROLL_OUT 66u
#define HYBRID_ENTITY_ACTION_CREAKING_ACTIVATE 67u
#define HYBRID_ENTITY_ACTION_CREAKING_DEACTIVATE 68u
#define HYBRID_ENTITY_ACTION_PIGLIN_ITEMS 84u
#define HYBRID_ENTITY_ACTION_PIGLIN_SET_ITEMS 85u
#define HYBRID_ENTITY_ACTION_SNIFFER_EXPLORED 86u
#define HYBRID_ENTITY_ACTION_SNIFFER_EXPLORE 87u
#define HYBRID_ENTITY_ACTION_SNIFFER_DIG_POSITION 88u
#define HYBRID_ENTITY_ACTION_SULFUR_CUBE_IGNITE 89u
#define HYBRID_ENTITY_ACTION_SULFUR_CUBE_SWALLOW 90u
#define HYBRID_ENTITY_ACTION_POTION_SPLASH 91u
#define HYBRID_ENTITY_ACTION_WITCH_DRINK 92u
#define HYBRID_ENTITY_ACTION_EXPLODE_POWER 93u
#define HYBRID_ENTITY_ACTION_PROJECTILE_HIT 94u
#define HYBRID_ENTITY_ACTION_PROJECTILE_CAN_HIT 95u
#define HYBRID_ENTITY_ACTION_HOOK_RESET 96u
#define HYBRID_ENTITY_ACTION_HOOK_RETRIEVE 97u
#define HYBRID_ENTITY_ACTION_COMBAT_ENTRIES 80u
#define HYBRID_ENTITY_ACTION_COMBAT_DEATH_MESSAGE 81u
#define HYBRID_ENTITY_ACTION_COMBAT_FALL_LOCATION 82u
#define HYBRID_ENTITY_ACTION_POST_EFFECTS 83u

/**
 * Flags of `EffectSpec::flags`.
 */
#define HYBRID_EFFECT_FLAG_AMBIENT 1u
#define HYBRID_EFFECT_FLAG_HIDE_PARTICLES 2u
#define HYBRID_EFFECT_FLAG_HIDE_ICON 4u

/**
 * Attribute modifier operations, as `/attribute`.
 */
#define HYBRID_ATTRIBUTE_OP_ADD_VALUE 0u
#define HYBRID_ATTRIBUTE_OP_ADD_MULTIPLIED_BASE 1u
#define HYBRID_ATTRIBUTE_OP_ADD_MULTIPLIED_TOTAL 2u

/**
 * Limits of entity queries.
 */
#define HYBRID_ENTITY_LIMITS_MAX_BOX_SIDE 2048u

/**
 * What a plugin goal controls (`GoalSpec::flags`), Vanilla's `Goal.Flag`.
 */
#define HYBRID_GOAL_FLAG_MOVE 1u
#define HYBRID_GOAL_FLAG_LOOK 2u
#define HYBRID_GOAL_FLAG_JUMP 4u
#define HYBRID_GOAL_FLAG_TARGET 8u

/**
 * What a plugin goal's tick does (`GoalAction::actions`).
 */
#define HYBRID_GOAL_ACTION_MOVE 1u
#define HYBRID_GOAL_ACTION_LOOK 2u
#define HYBRID_GOAL_ACTION_JUMP 4u
#define HYBRID_GOAL_ACTION_TARGET 8u
#define HYBRID_GOAL_ACTION_STOP 16u

/**
 * Which Vanilla goals `clear_goals` removes.
 */
#define HYBRID_GOAL_CLEAR_GOALS 1u
#define HYBRID_GOAL_CLEAR_TARGETS 2u

/**
 * Since 1.1. How a mob's navigation finds its paths (`nav_flags`), as Paper's
 * `Pathfinder` sets them.
 */
#define HYBRID_NAV_FLAG_OPEN_DOORS 1u
#define HYBRID_NAV_FLAG_PASS_DOORS 2u
#define HYBRID_NAV_FLAG_FLOAT 4u

/**
 * Since 1.1. Marks of a `PathPoint`.
 */
#define HYBRID_PATH_POINT_NEXT 1u
#define HYBRID_PATH_POINT_REACHES 2u

/**
 * What an NPC starts with (`NpcSpec::flags`).
 */
#define HYBRID_NPC_FLAG_LISTED 1u
#define HYBRID_NPC_FLAG_AI 2u

/**
 * Since 1.8. Properties of a world for `prop` and `set_prop`.
 */
#define HYBRID_WORLD_PROP_VOID_DAMAGE 1u
#define HYBRID_WORLD_PROP_VOID_DAMAGE_AMOUNT 2u
#define HYBRID_WORLD_PROP_VOID_DAMAGE_OFFSET 3u
#define HYBRID_WORLD_PROP_BLOCK_ENTITIES 4u
#define HYBRID_WORLD_PROP_TICKING_BLOCK_ENTITIES 5u
#define HYBRID_WORLD_PROP_HARDCORE 6u
#define HYBRID_WORLD_PROP_DIFFICULTY 7u
#define HYBRID_WORLD_PROP_RAINING 8u
#define HYBRID_WORLD_PROP_THUNDERING 9u
#define HYBRID_WORLD_PROP_MAX_TNT_PER_TICK 10u

/**
 * Since 1.10. Which points of interest `poi` finds (Paper's `PoiType.Occupancy`,
 * Vanilla's `PoiManager.Occupancy`).
 */
#define HYBRID_POI_OCCUPANCY_HAS_SPACE 0u
#define HYBRID_POI_OCCUPANCY_IS_OCCUPIED 1u
#define HYBRID_POI_OCCUPANCY_ANY 2u

/**
 * Since 1.8. Whose plugin data `plugin_data` and `set_plugin_data` mean.
 */
#define HYBRID_DATA_SCOPE_WORLD 0u
#define HYBRID_DATA_SCOPE_CHUNK 1u

/**
 * Weather.
 */
#define HYBRID_WEATHER_CLEAR 0u
#define HYBRID_WEATHER_RAIN 1u
#define HYBRID_WEATHER_THUNDER 2u

/**
 * The environment of a world: its dimension type.
 */
#define HYBRID_ENVIRONMENT_NORMAL 0u
#define HYBRID_ENVIRONMENT_NETHER 1u
#define HYBRID_ENVIRONMENT_THE_END 2u
#define HYBRID_ENVIRONMENT_CUSTOM 3u

/**
 * Since 1.5. The categories of natural spawning (`MobCategory` without `misc`, in
 * Vanilla's order): `spawn_limit`, `ticks_per_spawn`.
 */
#define HYBRID_SPAWN_CATEGORY_MONSTER 0u
#define HYBRID_SPAWN_CATEGORY_CREATURE 1u
#define HYBRID_SPAWN_CATEGORY_AMBIENT 2u
#define HYBRID_SPAWN_CATEGORY_AXOLOTLS 3u
#define HYBRID_SPAWN_CATEGORY_UNDERGROUND_WATER_CREATURE 4u
#define HYBRID_SPAWN_CATEGORY_WATER_CREATURE 5u
#define HYBRID_SPAWN_CATEGORY_WATER_AMBIENT 6u

/**
 * Since 1.5. What natural spawning spawns in a world (`spawn_flags`, Bukkit's
 * `setSpawnFlags`); both by default.
 */
#define HYBRID_SPAWN_FLAG_MONSTERS 1u
#define HYBRID_SPAWN_FLAG_ANIMALS 2u

/**
 * Since 1.5. Actions of `dragon_fight_act` (Bukkit's `DragonBattle`).
 */
#define HYBRID_DRAGON_FIGHT_ACTION_GENERATE_PORTAL 1u
#define HYBRID_DRAGON_FIGHT_ACTION_RESET_CRYSTALS 2u
#define HYBRID_DRAGON_FIGHT_ACTION_SET_RESPAWN_PHASE 3u
#define HYBRID_DRAGON_FIGHT_ACTION_INITIATE_RESPAWN 4u
#define HYBRID_DRAGON_FIGHT_ACTION_SET_PREVIOUSLY_KILLED 5u
#define HYBRID_DRAGON_FIGHT_ACTION_SPAWN_GATEWAY 6u

/**
 * Flags of `WorldCreate`.
 */
#define HYBRID_WORLD_CREATE_FLAG_SEED 1u
#define HYBRID_WORLD_CREATE_FLAG_NO_STRUCTURES 2u
#define HYBRID_WORLD_CREATE_FLAG_EXISTING 4u
#define HYBRID_WORLD_CREATE_FLAG_SPAWN 8u
#define HYBRID_WORLD_CREATE_FLAG_FLAT_BASE 16u
#define HYBRID_WORLD_CREATE_FLAG_AMPLIFIED_BASE 32u
#define HYBRID_WORLD_CREATE_FLAG_LARGE_BIOMES_BASE 64u

/**
 * Flags of `WorldInfo`.
 */
#define HYBRID_WORLD_FLAG_LOADED 1u
#define HYBRID_WORLD_FLAG_EXTRA 2u

/**
 * Flags of an explosion (`explode`, the event `ENTITY_EXPLODE`).
 */
#define HYBRID_EXPLODE_FLAG_BREAK_BLOCKS 1u
#define HYBRID_EXPLODE_FLAG_FIRE 2u

/**
 * What a ray stops at (`raytrace`).
 */
#define HYBRID_RAYTRACE_FLAG_BLOCKS 1u
#define HYBRID_RAYTRACE_FLAG_FLUIDS 2u
#define HYBRID_RAYTRACE_FLAG_ENTITIES 4u
#define HYBRID_RAYTRACE_FLAG_OUTLINE 8u
#define HYBRID_RAYTRACE_FLAG_SOURCE_FLUIDS 16u

/**
 * What `place_feature` does (`FeatureSpec::flags`).
 */
#define HYBRID_FEATURE_FLAG_SEEDED 1u
#define HYBRID_FEATURE_FLAG_CAPTURE 2u

/**
 * What a ray hit (`RayHit::kind`).
 */
#define HYBRID_RAY_HIT_MISS 0u
#define HYBRID_RAY_HIT_BLOCK 1u
#define HYBRID_RAY_HIT_ENTITY 2u

/**
 * What collision queries collide with besides blocks (`collision_boxes`, `box_check`).
 */
#define HYBRID_COLLIDE_FLAG_BORDER 1u

/**
 * What `box_check` found in a box.
 */
#define HYBRID_BOX_HIT_COLLISION 1u
#define HYBRID_BOX_HIT_LIQUID 2u

/**
 * Bits of `MoveQuery::flags`, `MoveResult::flags` and of the event `PLAYER_MOVE`.
 */
#define HYBRID_MOVE_FLAG_ON_GROUND 1u
#define HYBRID_MOVE_FLAG_COLLIDED_X 2u
#define HYBRID_MOVE_FLAG_COLLIDED_Y 4u
#define HYBRID_MOVE_FLAG_COLLIDED_Z 8u
#define HYBRID_MOVE_FLAG_HORIZONTAL_COLLISION 16u

/**
 * How `strike_lightning` strikes. Since 1.1.
 */
#define HYBRID_LIGHTNING_FLAG_VISUAL_ONLY 1u

/**
 * Limits of `set_view_distance` and `set_simulation_distance` in chunks. Since 1.3.
 */
#define HYBRID_DISTANCE_LIMITS_MIN 2
#define HYBRID_DISTANCE_LIMITS_MAX 32

/**
 * Limits of the physics queries.
 */
#define HYBRID_QUERY_LIMITS_MAX_EXTENT 64u
#define HYBRID_QUERY_LIMITS_MAX_POI_RADIUS 256u

/**
 * How blocks are changed (`set`, `set_box`): `UPDATE` or `NO_PHYSICS`, since 1.8
 * optionally with `SKIP_BLOCK_ENTITY_DROPS`. Other bits are invalid.
 */
#define HYBRID_SET_MODE_UPDATE 0u
#define HYBRID_SET_MODE_NO_PHYSICS 1u
#define HYBRID_SET_MODE_SKIP_BLOCK_ENTITY_DROPS 256u

/**
 * Limits of block boxes.
 */
#define HYBRID_BLOCK_LIMITS_MAX_BOX_VOLUME 16777216u

/**
 * Since 1.6. Properties of a block position for `prop` and `set_prop`.
 */
#define HYBRID_BLOCK_PROP_TEMPERATURE 1u
#define HYBRID_BLOCK_PROP_SIGN_EDITOR 2u
#define HYBRID_BLOCK_PROP_LID_OPEN 3u
#define HYBRID_BLOCK_PROP_CHEST_BLOCKED 4u
#define HYBRID_BLOCK_PROP_FURNACE_COOK_SPEED 5u
#define HYBRID_BLOCK_PROP_CAMPFIRE_STOPPED 6u
#define HYBRID_BLOCK_PROP_BREWING_RECIPE_TIME 7u
#define HYBRID_BLOCK_PROP_SCULK_LISTENER_RANGE 8u
#define HYBRID_BLOCK_PROP_CREAKING_HEART_CREAKING 9u
#define HYBRID_BLOCK_PROP_ENDER_CHEST_BLOCKED 10u
#define HYBRID_BLOCK_PROP_CLEAR_CUSTOM_NAME 11u
#define HYBRID_BLOCK_PROP_CLEAR_PROFILE 12u
#define HYBRID_BLOCK_PROP_CLEAR_NOTE_BLOCK_SOUND 13u
#define HYBRID_BLOCK_PROP_CLEAR_EXIT_PORTAL 14u
#define HYBRID_BLOCK_PROP_CLEAR_FLOWER 15u

/**
 * Since 1.7. Actions of `Blocks::act` on the block at a position. Each says what it
 * takes from `BlockActionSpec` and what it writes; `status::INVALID_ARGUMENT` for
 * a block of another kind.
 */
#define HYBRID_BLOCK_ACTION_JUKEBOX_START 1u
#define HYBRID_BLOCK_ACTION_JUKEBOX_EJECT 2u
#define HYBRID_BLOCK_ACTION_POT_WOBBLE 3u
#define HYBRID_BLOCK_ACTION_CATALYST_BLOOM 4u
#define HYBRID_BLOCK_ACTION_SHRIEKER_SHRIEK 5u
#define HYBRID_BLOCK_ACTION_CREAKING_HEART_SPAWN 6u
#define HYBRID_BLOCK_ACTION_CREAKING_HEART_SPREAD 7u
#define HYBRID_BLOCK_ACTION_BREAK_AS_PLAYER 8u

/**
 * What `destroy` does besides removing the block. Since 1.1.
 */
#define HYBRID_DESTROY_FLAG_DROP_ITEMS 1u
#define HYBRID_DESTROY_FLAG_DROP_XP 2u
#define HYBRID_DESTROY_FLAG_EFFECTS 4u
#define HYBRID_DESTROY_FLAG_CHECK_TOOL 8u

/**
 * Which redstone signal `signal` reads. Since 1.1.
 */
#define HYBRID_SIGNAL_KIND_DIRECT_TO 0u
#define HYBRID_SIGNAL_KIND_NEIGHBOR 1u
#define HYBRID_SIGNAL_KIND_SIGNAL 2u
#define HYBRID_SIGNAL_KIND_DIRECT 3u

/**
 * Which tick `tick_block` runs. Since 1.1.
 */
#define HYBRID_TICK_KIND_SCHEDULED 0u
#define HYBRID_TICK_KIND_RANDOM 1u
#define HYBRID_TICK_KIND_FLUID 2u

/**
 * Which support of a face `face_sturdy` checks (`SupportType`). Since 1.4.
 */
#define HYBRID_SUPPORT_TYPE_FULL 0u
#define HYBRID_SUPPORT_TYPE_CENTER 1u
#define HYBRID_SUPPORT_TYPE_RIGID 2u

/**
 * Since 1.10. The heightmaps of a chunk Vanilla keeps (`Heightmap.Types`) for
 * `heights`.
 */
#define HYBRID_HEIGHTMAP_WORLD_SURFACE 0u
#define HYBRID_HEIGHTMAP_OCEAN_FLOOR 1u
#define HYBRID_HEIGHTMAP_MOTION_BLOCKING 2u
#define HYBRID_HEIGHTMAP_MOTION_BLOCKING_NO_LEAVES 3u

/**
 * How far a chunk is loaded, Vanilla's `FullChunkStatus`.
 */
#define HYBRID_CHUNK_STATE_UNLOADED 0u
#define HYBRID_CHUNK_STATE_FULL 1u
#define HYBRID_CHUNK_STATE_BLOCK_TICKING 2u
#define HYBRID_CHUNK_STATE_ENTITY_TICKING 3u

/**
 * Options of `read` and `write` (`ChunkData::flags`).
 */
#define HYBRID_BATCH_FLAG_LOAD 1u
#define HYBRID_BATCH_FLAG_UPDATE 2u

/**
 * Since 1.4. Limits of the chunks interface.
 */
#define HYBRID_CHUNK_LIMITS_MAX_CAPTURE_BATCH 4096u

/**
 * Options of `request`.
 */
#define HYBRID_CHUNK_REQUEST_FLAG_GENERATE 1u

/**
 * Since 1.6. Kinds of `Holder`: what holds the slots.
 */
#define HYBRID_HOLDER_ENTITY 1u
#define HYBRID_HOLDER_BLOCK 2u
#define HYBRID_HOLDER_BLOCK_ENTITY 3u
#define HYBRID_HOLDER_CONTAINER 4u
#define HYBRID_HOLDER_MENU 5u

/**
 * The owner of a live menu's top slots.
 */
#define HYBRID_MENU_OWNER_BLOCK 1u
#define HYBRID_MENU_OWNER_DOUBLE 2u
#define HYBRID_MENU_OWNER_PLAYER 3u
#define HYBRID_MENU_OWNER_ENDER 4u
#define HYBRID_MENU_OWNER_TRADER 5u
#define HYBRID_MENU_OWNER_STATION 6u

/**
 * Recipe types, as the recipe files name them.
 */
#define HYBRID_RECIPE_TYPE_UNKNOWN 0u
#define HYBRID_RECIPE_TYPE_SHAPED 1u
#define HYBRID_RECIPE_TYPE_SHAPELESS 2u
#define HYBRID_RECIPE_TYPE_TRANSMUTE 3u
#define HYBRID_RECIPE_TYPE_SMELTING 4u
#define HYBRID_RECIPE_TYPE_BLASTING 5u
#define HYBRID_RECIPE_TYPE_SMOKING 6u
#define HYBRID_RECIPE_TYPE_CAMPFIRE_COOKING 7u
#define HYBRID_RECIPE_TYPE_STONECUTTING 8u
#define HYBRID_RECIPE_TYPE_SMITHING_TRANSFORM 9u
#define HYBRID_RECIPE_TYPE_SMITHING_TRIM 10u
#define HYBRID_RECIPE_TYPE_BREWING 11u

/**
 * Recipe book categories, as the recipe files name them.
 */
#define HYBRID_RECIPE_CATEGORY_UNKNOWN 0u
#define HYBRID_RECIPE_CATEGORY_BUILDING 1u
#define HYBRID_RECIPE_CATEGORY_REDSTONE 2u
#define HYBRID_RECIPE_CATEGORY_EQUIPMENT 3u
#define HYBRID_RECIPE_CATEGORY_MISC 4u
#define HYBRID_RECIPE_CATEGORY_FOOD 5u
#define HYBRID_RECIPE_CATEGORY_BLOCKS 6u

/**
 * What a `RecipeChoice` names.
 */
#define HYBRID_CHOICE_KIND_UNKNOWN 0u
#define HYBRID_CHOICE_KIND_ITEM 1u
#define HYBRID_CHOICE_KIND_TAG 2u
#define HYBRID_CHOICE_KIND_STACK 3u

/**
 * Advancement frames (`AdvancementType`).
 */
#define HYBRID_ADVANCEMENT_FRAME_TASK 0u
#define HYBRID_ADVANCEMENT_FRAME_CHALLENGE 1u
#define HYBRID_ADVANCEMENT_FRAME_GOAL 2u

/**
 * Protocol states of packets.
 */
#define HYBRID_PACKET_STATE_HANDSHAKE 0u
#define HYBRID_PACKET_STATE_STATUS 1u
#define HYBRID_PACKET_STATE_LOGIN 2u
#define HYBRID_PACKET_STATE_CONFIGURATION 3u
#define HYBRID_PACKET_STATE_PLAY 4u

/**
 * Packet directions.
 */
#define HYBRID_PACKET_DIRECTION_CLIENTBOUND 0u
#define HYBRID_PACKET_DIRECTION_SERVERBOUND 1u

/**
 * Special packet ids.
 */
#define HYBRID_PACKET_ID_ANY -1

/**
 * Flags of a packet listener (`PacketSpec::flags`).
 */
#define HYBRID_PACKET_LISTEN_BROADCAST 1u
#define HYBRID_PACKET_LISTEN_IGNORE_CANCELLED 2u
#define HYBRID_PACKET_LISTEN_CONCURRENT 4u

/**
 * Flags of a packet event (`PacketEvent::flags`).
 */
#define HYBRID_PACKET_EVENT_BROADCAST 1u
#define HYBRID_PACKET_EVENT_REPLACED 2u

/**
 * Flags of `send` and `receive`.
 */
#define HYBRID_PACKET_SEND_SKIP_LISTENERS 1u

/**
 * Where `PacketOut::insert` and `PacketOut::transaction` put a packet.
 */
#define HYBRID_PACKET_PLACE_BEFORE 0u
#define HYBRID_PACKET_PLACE_AFTER 1u

/**
 * Transaction ids.
 */
#define HYBRID_TRANSACTION_ID_FIRST 1073741824

/**
 * Limits of the network interface.
 */
#define HYBRID_NETWORK_LIMITS_MAX_BODY 8388608u
#define HYBRID_NETWORK_LIMITS_MAX_PLUGIN_MESSAGE 32767u
#define HYBRID_NETWORK_LIMITS_MAX_CHANNELS 128u
#define HYBRID_NETWORK_LIMITS_MAX_PENDING_TRANSACTIONS 65536u

/**
 * When a chunk populator runs (`PopulatorSpec::stage`).
 */
#define HYBRID_GEN_STAGE_AFTER_SURFACE 1u
#define HYBRID_GEN_STAGE_AFTER_FEATURES 2u

/**
 * The generation steps of a plugin generator (`GenStepMask`): flags of the masks and
 * the ids `run_step` gets. In each step the built-in part runs first, then the
 * plugin's.
 */
#define HYBRID_GEN_STEP_NOISE 1u
#define HYBRID_GEN_STEP_SURFACE 2u
#define HYBRID_GEN_STEP_CAVES 4u
#define HYBRID_GEN_STEP_DECORATIONS 8u
#define HYBRID_GEN_STEP_STRUCTURES 16u
#define HYBRID_GEN_STEP_MOBS 32u
#define HYBRID_GEN_STEP_BIOMES 64u
#define HYBRID_GEN_STEP_POPULATE 128u
#define HYBRID_GEN_STEP_BEDROCK 256u

/**
 * Since 1.2. The records of a player in a player data store.
 */
#define HYBRID_PLAYER_RECORD_DATA 1u
#define HYBRID_PLAYER_RECORD_STATS 2u
#define HYBRID_PLAYER_RECORD_ADVANCEMENTS 3u

/**
 * Flags of `GeneratorSpec::flags`.
 */
#define HYBRID_GENERATOR_FLAG_REPLACE 1u
#define HYBRID_GENERATOR_FLAG_BLOCK_ENTITIES 2u

/**
 * Limits of hosting.
 */
#define HYBRID_HOSTING_LIMITS_MAX_HOSTED_PLUGINS 4096u

/**
 * Since 1.1. States of a child plugin (`set_child_state`).
 */
#define HYBRID_CHILD_STATE_LOADING 0u
#define HYBRID_CHILD_STATE_ENABLED 1u
#define HYBRID_CHILD_STATE_DISABLED 2u

/**
 * Limits of forms.
 */
#define HYBRID_FORM_LIMITS_MAX_FORM_JSON 262144u

/**
 * Which optional fields of `LootParams` are set (`LootParams::flags`).
 */
#define HYBRID_LOOT_FLAG_SEED 1u
#define HYBRID_LOOT_FLAG_ENTITY 2u
#define HYBRID_LOOT_FLAG_KILLER 4u

/**
 * Raid states (`Raid.RaidStatus`, `RaidInfo::status`).
 */
#define HYBRID_RAID_STATUS_ONGOING 0u
#define HYBRID_RAID_STATUS_VICTORY 1u
#define HYBRID_RAID_STATUS_LOSS 2u
#define HYBRID_RAID_STATUS_STOPPED 3u

/**
 * Flags of `MapInfo`.
 */
#define HYBRID_MAP_FLAG_TRACKING_POSITION 1u
#define HYBRID_MAP_FLAG_UNLIMITED_TRACKING 2u
#define HYBRID_MAP_FLAG_LOCKED 4u

/**
 * Limits of maps.
 */
#define HYBRID_MAP_LIMITS_COLORS 16384u
#define HYBRID_MAP_LIMITS_MAX_SCALE 4u

/**
 * Animations of an entity (`AnimationSpec::kind`).
 */
#define HYBRID_ANIMATION_SWING_MAIN_HAND 0u
#define HYBRID_ANIMATION_SWING_OFF_HAND 1u
#define HYBRID_ANIMATION_WAKE_UP 2u
#define HYBRID_ANIMATION_CRITICAL_HIT 3u
#define HYBRID_ANIMATION_MAGIC_CRITICAL_HIT 4u
#define HYBRID_ANIMATION_HURT 5u
#define HYBRID_ANIMATION_PICKUP 6u
#define HYBRID_ANIMATION_ENTITY_EVENT 7u

/**
 * Screens over the whole view (`Client::show_screen`).
 */
#define HYBRID_SCREEN_CREDITS 0u
#define HYBRID_SCREEN_DEMO 1u
#define HYBRID_SCREEN_ELDER_GUARDIAN 2u
#define HYBRID_SCREEN_ELDER_GUARDIAN_SILENT 3u

/**
 * Points of an entity (`LookSpec`).
 */
#define HYBRID_LOOK_ANCHOR_FEET 0u
#define HYBRID_LOOK_ANCHOR_EYES 1u

/**
 * Flags of `LookSpec::flags`.
 */
#define HYBRID_LOOK_FLAG_AT_ENTITY 1u

/**
 * Flags of `LevelEventSpec::flags`.
 */
#define HYBRID_LEVEL_EVENT_FLAG_GLOBAL 1u

/**
 * Flags of a boss bar (`BarSpec::flags`).
 */
#define HYBRID_BAR_FLAG_DARKEN_SCREEN 1u
#define HYBRID_BAR_FLAG_PLAY_MUSIC 2u
#define HYBRID_BAR_FLAG_CREATE_FOG 4u

/**
 * Flags of a team of a board (`TeamSpec::flags`).
 */
#define HYBRID_TEAM_FLAG_FRIENDLY_FIRE 1u
#define HYBRID_TEAM_FLAG_SEE_FRIENDLY_INVISIBLES 2u

/**
 * Flags of a tab list entry (`TabEntry::flags`).
 */
#define HYBRID_TAB_FLAG_LISTED 1u
#define HYBRID_TAB_FLAG_SHOW_HAT 2u

/**
 * Flags of a map update (`MapUpdate::flags`).
 */
#define HYBRID_MAP_UPDATE_FLAG_LOCKED 1u
#define HYBRID_MAP_UPDATE_FLAG_COLORS 2u
#define HYBRID_MAP_UPDATE_FLAG_CURSORS 4u

/**
 * Actions of `Client::chat_completions`.
 */
#define HYBRID_COMPLETION_ACTION_ADD 0u
#define HYBRID_COMPLETION_ACTION_REMOVE 1u
#define HYBRID_COMPLETION_ACTION_SET 2u

/**
 * Kinds of server links (`ServerLink::kind`), Vanilla's `KnownLinkType` ids.
 */
#define HYBRID_SERVER_LINK_REPORT_BUG 0u
#define HYBRID_SERVER_LINK_COMMUNITY_GUIDELINES 1u
#define HYBRID_SERVER_LINK_SUPPORT 2u
#define HYBRID_SERVER_LINK_STATUS 3u
#define HYBRID_SERVER_LINK_FEEDBACK 4u
#define HYBRID_SERVER_LINK_COMMUNITY 5u
#define HYBRID_SERVER_LINK_WEBSITE 6u
#define HYBRID_SERVER_LINK_FORUMS 7u
#define HYBRID_SERVER_LINK_NEWS 8u
#define HYBRID_SERVER_LINK_ANNOUNCEMENTS 9u
#define HYBRID_SERVER_LINK_CUSTOM 4294967295u

/**
 * Limits of the client views.
 */
#define HYBRID_CLIENT_LIMITS_MAX_HANDLES 4096u
#define HYBRID_CLIENT_LIMITS_MAX_COOKIE 5120u
#define HYBRID_CLIENT_LIMITS_MAX_LINKS 64u
#define HYBRID_CLIENT_LIMITS_MAX_NAMES 4096u

/**
 * Rotations of a placed template (`PlaceSpec::rotation`), clockwise seen from above.
 */
#define HYBRID_ROTATION_NONE 0u
#define HYBRID_ROTATION_CLOCKWISE_90 1u
#define HYBRID_ROTATION_CLOCKWISE_180 2u
#define HYBRID_ROTATION_COUNTERCLOCKWISE_90 3u

/**
 * Mirrors of a placed template (`PlaceSpec::mirror`).
 */
#define HYBRID_MIRROR_NONE 0u
#define HYBRID_MIRROR_LEFT_RIGHT 1u
#define HYBRID_MIRROR_FRONT_BACK 2u

/**
 * Flags of `Structures::capture`.
 */
#define HYBRID_CAPTURE_FLAG_ENTITIES 1u

/**
 * Flags of `PlaceSpec::flags`.
 */
#define HYBRID_PLACE_FLAG_ENTITIES 1u
#define HYBRID_PLACE_FLAG_STRICT 2u

/**
 * Flags of `Structures::store`.
 */
#define HYBRID_STORE_FLAG_SAVE 1u

/**
 * Flags of `Structures::forget`.
 */
#define HYBRID_FORGET_FLAG_DELETE 1u

/**
 * Special palette indices (`PlaceSpec::palette`).
 */
#define HYBRID_PALETTE_RANDOM -1

/**
 * Why a chunk stays (`TrimChunk::keep`, `TrimArea::keep`).
 */
#define HYBRID_TRIM_KEEP_NONE 0u
#define HYBRID_TRIM_KEEP_INHABITED 1u
#define HYBRID_TRIM_KEEP_BLOCK_ENTITY 2u
#define HYBRID_TRIM_KEEP_ENTITY 3u
#define HYBRID_TRIM_KEEP_PROTECTED 4u
#define HYBRID_TRIM_KEEP_SPAWN 5u
#define HYBRID_TRIM_KEEP_PLAYER 6u
#define HYBRID_TRIM_KEEP_UNKNOWN_DATA 7u
#define HYBRID_TRIM_KEEP_UNREADABLE 8u

/**
 * The record folders of a dimension (`Trim::regions`).
 */
#define HYBRID_TRIM_FOLDER_REGION 0u
#define HYBRID_TRIM_FOLDER_POI 1u

/**
 * World formats (`TrimWorld::format`).
 */
#define HYBRID_TRIM_FORMAT_ANVIL 0u
#define HYBRID_TRIM_FORMAT_HYBRID 1u

#ifdef __cplusplus
}
#endif

#endif /* HYBRID_H */
