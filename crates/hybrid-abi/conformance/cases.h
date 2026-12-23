/* The host conformance cases of the Hybrid plugin ABI 1.3, generated from
 * hybrid-abi. Do not edit. Included by conformance.c, which defines the conf_* helpers. */
/* SPDX-License-Identifier: Apache-2.0 */

/* Callbacks the plugin hands to the host. */
static SoulStatus conf_cb_AudioCategoryFn(void *user, const SoulAudioCategorySpec *spec) {
    (void)spec;
    conf_callback(user, "AudioCategoryFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_AudioCategoryRemoveFn(void *user, SoulStr id) {
    (void)id;
    conf_callback(user, "AudioCategoryRemoveFn");
    return SOUL_STATUS_OK;
}
static void conf_cb_AudioCloseFn(void *user, uint64_t handle) {
    (void)handle;
    conf_callback(user, "AudioCloseFn");
}
static SoulStatus conf_cb_AudioCodecFn(void *user, uint64_t codec, SoulBytes data, const SoulByteSink *out) {
    (void)codec;
    (void)data;
    (void)out;
    conf_callback(user, "AudioCodecFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_AudioCodecOpenFn(void *user, uint32_t kind, uint32_t mode, uint64_t *out) {
    (void)kind;
    (void)mode;
    (void)out;
    conf_callback(user, "AudioCodecOpenFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_AudioFrameFn(void *user, uint64_t channel, uint32_t format, SoulBytes data, uint32_t flags) {
    (void)channel;
    (void)format;
    (void)data;
    (void)flags;
    conf_callback(user, "AudioFrameFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_AudioOpenFn(void *user, const SoulAudioChannelSpec *spec, uint64_t *out) {
    (void)spec;
    (void)out;
    conf_callback(user, "AudioOpenFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_AudioStateFn(void *user, SoulUuid player, SoulAudioVoiceState *out) {
    (void)player;
    (void)out;
    conf_callback(user, "AudioStateFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_AudioTargetFn(void *user, uint64_t channel, SoulUuid player, SoulBool add) {
    (void)channel;
    (void)player;
    (void)add;
    conf_callback(user, "AudioTargetFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_AudioUpdateFn(void *user, uint64_t channel, const SoulAudioChannelSpec *spec) {
    (void)channel;
    (void)spec;
    conf_callback(user, "AudioUpdateFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_ClickCallbackFn(void *user, SoulContext *ctx, SoulUuid player, SoulStr payload) {
    (void)ctx;
    (void)player;
    (void)payload;
    conf_callback(user, "ClickCallbackFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_CommandFn(void *user, SoulContext *ctx, const SoulCommandInvocation *invocation, int32_t *result) {
    (void)ctx;
    (void)invocation;
    (void)result;
    conf_callback(user, "CommandFn");
    return SOUL_STATUS_OK;
}
static SoulBool conf_cb_ContextGoalCheckFn(void *user, SoulContext *ctx, const SoulGoalMob *mob) {
    (void)ctx;
    (void)mob;
    conf_callback(user, "ContextGoalCheckFn");
    return 0;
}
static void conf_cb_ContextGoalFn(void *user, SoulContext *ctx, const SoulGoalMob *mob) {
    (void)ctx;
    (void)mob;
    conf_callback(user, "ContextGoalFn");
}
static void conf_cb_ContextGoalTickFn(void *user, SoulContext *ctx, const SoulGoalMob *mob, SoulGoalAction *action) {
    (void)ctx;
    (void)mob;
    (void)action;
    conf_callback(user, "ContextGoalTickFn");
}
static SoulStatus conf_cb_DensityCreateFn(void *user, const SoulGenWorld *world, SoulDensityInstance *out) {
    (void)world;
    (void)out;
    conf_callback(user, "DensityCreateFn");
    return SOUL_STATUS_OK;
}
static void conf_cb_DensityDestroyFn(void *instance) {
    (void)instance;
    conf_callback(NULL, "DensityDestroyFn");
}
static SoulStatus conf_cb_DensitySampleFn(void *instance, const SoulDensityGrid *grid, SoulItemsMut_f32 out) {
    (void)instance;
    (void)grid;
    (void)out;
    conf_callback(NULL, "DensitySampleFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_EconomyBalanceFn(void *user, SoulUuid account, SoulStr currency, double *out) {
    (void)account;
    (void)currency;
    (void)out;
    conf_callback(user, "EconomyBalanceFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_EconomyChangeFn(void *user, uint32_t kind, SoulUuid account, SoulUuid other, SoulStr currency, double amount, SoulEconomyResult *result) {
    (void)kind;
    (void)account;
    (void)other;
    (void)currency;
    (void)amount;
    (void)result;
    conf_callback(user, "EconomyChangeFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_EconomyCreateFn(void *user, SoulUuid account) {
    (void)account;
    conf_callback(user, "EconomyCreateFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_EconomyHasFn(void *user, SoulUuid account, SoulBool *out) {
    (void)account;
    (void)out;
    conf_callback(user, "EconomyHasFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_EconomyTextFn(void *user, uint32_t kind, SoulStr currency, double amount, const SoulByteSink *out) {
    (void)kind;
    (void)currency;
    (void)amount;
    (void)out;
    conf_callback(user, "EconomyTextFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_EventFn(void *user, SoulContext *ctx, SoulEventHeader *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "EventFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorBiomesFn(void *instance, SoulItems_BlockPos positions, SoulItemsMut_u32 out) {
    (void)instance;
    (void)positions;
    (void)out;
    conf_callback(NULL, "GeneratorBiomesFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorCarversFn(void *instance, const SoulListSink_GenCarverRule *out) {
    (void)instance;
    (void)out;
    conf_callback(NULL, "GeneratorCarversFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorCreateFn(void *user, const SoulGenWorld *world, void **instance) {
    (void)world;
    (void)instance;
    conf_callback(user, "GeneratorCreateFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorDensitiesFn(void *instance, const SoulListSink_GenDensity *out) {
    (void)instance;
    (void)out;
    conf_callback(NULL, "GeneratorDensitiesFn");
    return SOUL_STATUS_OK;
}
static void conf_cb_GeneratorDestroyFn(void *instance) {
    (void)instance;
    conf_callback(NULL, "GeneratorDestroyFn");
}
static SoulStatus conf_cb_GeneratorFeatureFactorsFn(void *instance, int32_t chunk_x, int32_t chunk_z, SoulItemsMut_f32 out) {
    (void)instance;
    (void)chunk_x;
    (void)chunk_z;
    (void)out;
    conf_callback(NULL, "GeneratorFeatureFactorsFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorFeaturesFn(void *instance, const SoulListSink_GenFeatureRule *out) {
    (void)instance;
    (void)out;
    conf_callback(NULL, "GeneratorFeaturesFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorPopulateDataFn(void *instance, SoulItems_GenChunk chunks, SoulItems_GenBlockEntity blocks, const SoulByteSink *entities) {
    (void)instance;
    (void)chunks;
    (void)blocks;
    (void)entities;
    conf_callback(NULL, "GeneratorPopulateDataFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorPopulateFn(void *instance, SoulItems_GenChunk chunks, const SoulByteSink *entities) {
    (void)instance;
    (void)chunks;
    (void)entities;
    conf_callback(NULL, "GeneratorPopulateFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorSpawnFn(void *instance, SoulBlockPos *out) {
    (void)instance;
    (void)out;
    conf_callback(NULL, "GeneratorSpawnFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorStepFn(void *instance, uint32_t step, SoulItems_GenChunk chunks) {
    (void)instance;
    (void)step;
    (void)chunks;
    conf_callback(NULL, "GeneratorStepFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GeneratorStepsFn(void *instance, SoulGenStepMask *out) {
    (void)instance;
    (void)out;
    conf_callback(NULL, "GeneratorStepsFn");
    return SOUL_STATUS_OK;
}
static SoulBool conf_cb_GoalCheckFn(void *user, const SoulGoalMob *mob) {
    (void)mob;
    conf_callback(user, "GoalCheckFn");
    return 0;
}
static void conf_cb_GoalFn(void *user, const SoulGoalMob *mob) {
    (void)mob;
    conf_callback(user, "GoalFn");
}
static void conf_cb_GoalTickFn(void *user, const SoulGoalMob *mob, SoulGoalAction *action) {
    (void)mob;
    (void)action;
    conf_callback(user, "GoalTickFn");
}
static void conf_cb_GroupsChangedFn(void *user, const SoulUuid *player, SoulStr group) {
    (void)player;
    (void)group;
    conf_callback(user, "GroupsChangedFn");
}
static SoulStatus conf_cb_GroupsListFn(void *user, const SoulUuid *player, SoulStr world, const SoulListSink_Str *out) {
    (void)player;
    (void)world;
    (void)out;
    conf_callback(user, "GroupsListFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_GroupsValueFn(void *user, const SoulUuid *player, SoulStr group, SoulStr world, uint32_t kind, SoulStr key, const SoulByteSink *out) {
    (void)player;
    (void)group;
    (void)world;
    (void)kind;
    (void)key;
    (void)out;
    conf_callback(user, "GroupsValueFn");
    return SOUL_STATUS_OK;
}
static void conf_cb_HangReportFn(void *user, const SoulByteSink *sink) {
    (void)sink;
    conf_callback(user, "HangReportFn");
}
static SoulStatus conf_cb_HttpFn(void *user, SoulContext *ctx, const SoulHttpEvent *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "HttpFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_PacketFn(void *user, SoulContext *ctx, SoulPacketEvent *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "PacketFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_PermissionFn(void *user, SoulUuid player, SoulStr node, uint32_t *out) {
    (void)player;
    (void)node;
    (void)out;
    conf_callback(user, "PermissionFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_PermissionWithLocationFn(void *user, SoulUuid player, SoulStr node, const SoulLocation *location, uint32_t *out) {
    (void)player;
    (void)node;
    (void)location;
    (void)out;
    conf_callback(user, "PermissionWithLocationFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_PlaceholderFn(void *user, const SoulUuid *player, SoulStr params, const SoulByteSink *out) {
    (void)player;
    (void)params;
    (void)out;
    conf_callback(user, "PlaceholderFn");
    return SOUL_STATUS_OK;
}
static void conf_cb_PlayerDataCloseFn(void *user) {
    conf_callback(user, "PlayerDataCloseFn");
}
static SoulStatus conf_cb_PlayerDataKnownFn(void *user, const SoulListSink_Uuid *out) {
    (void)out;
    conf_callback(user, "PlayerDataKnownFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_PlayerDataOpenFn(void *user, const SoulPlayerDataWorld *world) {
    (void)world;
    conf_callback(user, "PlayerDataOpenFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_PlayerDataReadFn(void *user, SoulUuid player, uint32_t record, const SoulByteSink *out) {
    (void)player;
    (void)record;
    (void)out;
    conf_callback(user, "PlayerDataReadFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_PlayerDataWriteFn(void *user, SoulUuid player, uint32_t record, SoulBytes data) {
    (void)player;
    (void)record;
    (void)data;
    conf_callback(user, "PlayerDataWriteFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_PopulateFn(void *user, const SoulGenWorld *world, SoulItems_GenChunk chunks) {
    (void)world;
    (void)chunks;
    conf_callback(user, "PopulateFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_ProtectionFn(void *user, const SoulProtectionQuery *query, uint32_t *out) {
    (void)query;
    (void)out;
    conf_callback(user, "ProtectionFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_RegistryEntryFn(void *user, SoulStr registry, SoulStr entry, SoulStr json, const SoulTextOut *out) {
    (void)registry;
    (void)entry;
    (void)json;
    (void)out;
    conf_callback(user, "RegistryEntryFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_SuggestFn(void *user, SoulContext *ctx, const SoulSuggestRequest *request, const SoulListSink_Str *sink) {
    (void)ctx;
    (void)request;
    (void)sink;
    conf_callback(user, "SuggestFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_TaskFn(void *user, SoulContext *ctx) {
    (void)ctx;
    conf_callback(user, "TaskFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_TransactionFn(void *user, SoulContext *ctx, const SoulTransactionEvent *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "TransactionFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_TransformBlockFn(void *user, SoulBlockPos pos, SoulBlockState current, SoulBlockState world, SoulBlockState *out) {
    (void)pos;
    (void)current;
    (void)world;
    (void)out;
    conf_callback(user, "TransformBlockFn");
    return SOUL_STATUS_OK;
}
static SoulStatus conf_cb_TransformEntityFn(void *user, SoulStr data, const SoulTextOut *data_out, SoulBool *keep) {
    (void)data;
    (void)data_out;
    (void)keep;
    conf_callback(user, "TransformEntityFn");
    return SOUL_STATUS_OK;
}

/* List sinks. */
static void conf_push_Aabb(void *state, const SoulAabb *item) { conf_pushed(state, item); }
static void conf_push_AdvancementInfo(void *state, const SoulAdvancementInfo *item) { conf_pushed(state, item); }
static void conf_push_AttributeModifier(void *state, const SoulAttributeModifier *item) { conf_pushed(state, item); }
static void conf_push_BedrockPlayer(void *state, const SoulBedrockPlayer *item) { conf_pushed(state, item); }
static void conf_push_BossBarInfo(void *state, const SoulBossBarInfo *item) { conf_pushed(state, item); }
static void conf_push_ClientInfo(void *state, const SoulClientInfo *item) { conf_pushed(state, item); }
static void conf_push_CriterionProgress(void *state, const SoulCriterionProgress *item) { conf_pushed(state, item); }
static void conf_push_DataValue(void *state, const SoulDataValue *item) { conf_pushed(state, item); }
static void conf_push_EntityBarInfo(void *state, const SoulEntityBarInfo *item) { conf_pushed(state, item); }
static void conf_push_EntityInfo(void *state, const SoulEntityInfo *item) { conf_pushed(state, item); }
static void conf_push_FeatureBlock(void *state, const SoulFeatureBlock *item) { conf_pushed(state, item); }
static void conf_push_GameInfo(void *state, const SoulGameInfo *item) { conf_pushed(state, item); }
static void conf_push_GoalInfo(void *state, const SoulGoalInfo *item) { conf_pushed(state, item); }
static void conf_push_ItemStack(void *state, const SoulItemStack *item) { conf_pushed(state, item); }
static void conf_push_KnownPlayer(void *state, const SoulKnownPlayer *item) { conf_pushed(state, item); }
static void conf_push_MerchantOffer(void *state, const SoulMerchantOffer *item) { conf_pushed(state, item); }
static void conf_push_ObjectiveInfo(void *state, const SoulObjectiveInfo *item) { conf_pushed(state, item); }
static void conf_push_PathPoint(void *state, const SoulPathPoint *item) { conf_pushed(state, item); }
static void conf_push_PlayerPosition(void *state, const SoulPlayerPosition *item) { conf_pushed(state, item); }
static void conf_push_PluginEntry(void *state, const SoulPluginEntry *item) { conf_pushed(state, item); }
static void conf_push_PoiHit(void *state, const SoulPoiHit *item) { conf_pushed(state, item); }
static void conf_push_RaidInfo(void *state, const SoulRaidInfo *item) { conf_pushed(state, item); }
static void conf_push_Recipe(void *state, const SoulRecipe *item) { conf_pushed(state, item); }
static void conf_push_ScoreInfo(void *state, const SoulScoreInfo *item) { conf_pushed(state, item); }
static void conf_push_ServerCommand(void *state, const SoulServerCommand *item) { conf_pushed(state, item); }
static void conf_push_ServerVersion(void *state, const SoulServerVersion *item) { conf_pushed(state, item); }
static void conf_push_ServiceProvider(void *state, const SoulServiceProvider *item) { conf_pushed(state, item); }
static void conf_push_Str(void *state, const SoulStr *item) { conf_pushed(state, item); }
static void conf_push_StructureRef(void *state, const SoulStructureRef *item) { conf_pushed(state, item); }
static void conf_push_TeamInfo(void *state, const SoulTeamInfo *item) { conf_pushed(state, item); }
static void conf_push_TrimArea(void *state, const SoulTrimArea *item) { conf_pushed(state, item); }
static void conf_push_TrimChunk(void *state, const SoulTrimChunk *item) { conf_pushed(state, item); }
static void conf_push_TrimRegion(void *state, const SoulTrimRegion *item) { conf_pushed(state, item); }
static void conf_push_Uuid(void *state, const SoulUuid *item) { conf_pushed(state, item); }
static void conf_push_WorldHandle(void *state, const SoulWorldHandle *item) { conf_pushed(state, item); }
static void conf_push_WorldInfo(void *state, const SoulWorldInfo *item) { conf_pushed(state, item); }
static void conf_push_i64(void *state, const int64_t *item) { conf_pushed(state, item); }
static void conf_push_u32(void *state, const uint32_t *item) { conf_pushed(state, item); }

/* Records. */
static void conf_fill_Aabb(ConfCall *c, SoulAabb *r);
static void conf_fill_AccessEntry(ConfCall *c, SoulAccessEntry *r);
static void conf_fill_ActionSpec(ConfCall *c, SoulActionSpec *r);
static void conf_fill_AnimationSpec(ConfCall *c, SoulAnimationSpec *r);
static void conf_fill_AnvilState(ConfCall *c, SoulAnvilState *r);
static void conf_fill_AttributeModifier(ConfCall *c, SoulAttributeModifier *r);
static void conf_fill_AudioCategorySpec(ConfCall *c, SoulAudioCategorySpec *r);
static void conf_fill_AudioChannelSpec(ConfCall *c, SoulAudioChannelSpec *r);
static void conf_fill_AudioSpec(ConfCall *c, SoulAudioSpec *r);
static void conf_fill_BarSpec(ConfCall *c, SoulBarSpec *r);
static void conf_fill_BiomeSearch(ConfCall *c, SoulBiomeSearch *r);
static void conf_fill_BlockActionSpec(ConfCall *c, SoulBlockActionSpec *r);
static void conf_fill_BlockBox(ConfCall *c, SoulBlockBox *r);
static void conf_fill_BlockChange(ConfCall *c, SoulBlockChange *r);
static void conf_fill_BlockUpdate(ConfCall *c, SoulBlockUpdate *r);
static void conf_fill_BorderInfo(ConfCall *c, SoulBorderInfo *r);
static void conf_fill_BossBarState(ConfCall *c, SoulBossBarState *r);
static void conf_fill_Broadcast(ConfCall *c, SoulBroadcast *r);
static void conf_fill_ChatSpec(ConfCall *c, SoulChatSpec *r);
static void conf_fill_ChildPlugin(ConfCall *c, SoulChildPlugin *r);
static void conf_fill_ChunkData(ConfCall *c, SoulChunkData *r);
static void conf_fill_ChunkRequestSpec(ConfCall *c, SoulChunkRequestSpec *r);
static void conf_fill_ClickCallbackSpec(ConfCall *c, SoulClickCallbackSpec *r);
static void conf_fill_ClientBorder(ConfCall *c, SoulClientBorder *r);
static void conf_fill_ClockInfo(ConfCall *c, SoulClockInfo *r);
static void conf_fill_CommandNode(ConfCall *c, SoulCommandNode *r);
static void conf_fill_CommandSpec(ConfCall *c, SoulCommandSpec *r);
static void conf_fill_ContextGoalSpec(ConfCall *c, SoulContextGoalSpec *r);
static void conf_fill_DamageSpec(ConfCall *c, SoulDamageSpec *r);
static void conf_fill_DataValue(ConfCall *c, SoulDataValue *r);
static void conf_fill_DensityFunctionSpec(ConfCall *c, SoulDensityFunctionSpec *r);
static void conf_fill_EconomySpec(ConfCall *c, SoulEconomySpec *r);
static void conf_fill_EffectSpec(ConfCall *c, SoulEffectSpec *r);
static void conf_fill_EntityBarState(ConfCall *c, SoulEntityBarState *r);
static void conf_fill_EquipmentItem(ConfCall *c, SoulEquipmentItem *r);
static void conf_fill_ExplosionSpec(ConfCall *c, SoulExplosionSpec *r);
static void conf_fill_FakeEntitySpec(ConfCall *c, SoulFakeEntitySpec *r);
static void conf_fill_FakePlayerSpec(ConfCall *c, SoulFakePlayerSpec *r);
static void conf_fill_FeatureSpec(ConfCall *c, SoulFeatureSpec *r);
static void conf_fill_GenChunk(ConfCall *c, SoulGenChunk *r);
static void conf_fill_GeneratorSpec(ConfCall *c, SoulGeneratorSpec *r);
static void conf_fill_GoalSpec(ConfCall *c, SoulGoalSpec *r);
static void conf_fill_GroupsListener(ConfCall *c, SoulGroupsListener *r);
static void conf_fill_GroupsSpec(ConfCall *c, SoulGroupsSpec *r);
static void conf_fill_HangReport(ConfCall *c, SoulHangReport *r);
static void conf_fill_Holder(ConfCall *c, SoulHolder *r);
static void conf_fill_HostedPlugin(ConfCall *c, SoulHostedPlugin *r);
static void conf_fill_HttpSpec(ConfCall *c, SoulHttpSpec *r);
static void conf_fill_LevelEventSpec(ConfCall *c, SoulLevelEventSpec *r);
static void conf_fill_Location(ConfCall *c, SoulLocation *r);
static void conf_fill_LookSpec(ConfCall *c, SoulLookSpec *r);
static void conf_fill_LootParams(ConfCall *c, SoulLootParams *r);
static void conf_fill_MapCursor(ConfCall *c, SoulMapCursor *r);
static void conf_fill_MapInfo(ConfCall *c, SoulMapInfo *r);
static void conf_fill_MapUpdate(ConfCall *c, SoulMapUpdate *r);
static void conf_fill_MenuSpec(ConfCall *c, SoulMenuSpec *r);
static void conf_fill_MenuTarget(ConfCall *c, SoulMenuTarget *r);
static void conf_fill_MerchantOffer(ConfCall *c, SoulMerchantOffer *r);
static void conf_fill_MoveQuery(ConfCall *c, SoulMoveQuery *r);
static void conf_fill_NpcSpec(ConfCall *c, SoulNpcSpec *r);
static void conf_fill_ObjectiveSpec(ConfCall *c, SoulObjectiveSpec *r);
static void conf_fill_Owner(ConfCall *c, SoulOwner *r);
static void conf_fill_PacketSpec(ConfCall *c, SoulPacketSpec *r);
static void conf_fill_ParticleSpec(ConfCall *c, SoulParticleSpec *r);
static void conf_fill_PatternKey(ConfCall *c, SoulPatternKey *r);
static void conf_fill_PlaceSpec(ConfCall *c, SoulPlaceSpec *r);
static void conf_fill_PlaceholderSpec(ConfCall *c, SoulPlaceholderSpec *r);
static void conf_fill_PlayerDataSpec(ConfCall *c, SoulPlayerDataSpec *r);
static void conf_fill_PopulatorSpec(ConfCall *c, SoulPopulatorSpec *r);
static void conf_fill_ProtectionQuery(ConfCall *c, SoulProtectionQuery *r);
static void conf_fill_ProtectionSpec(ConfCall *c, SoulProtectionSpec *r);
static void conf_fill_RaySpec(ConfCall *c, SoulRaySpec *r);
static void conf_fill_Recipe(ConfCall *c, SoulRecipe *r);
static void conf_fill_RecipeChoice(ConfCall *c, SoulRecipeChoice *r);
static void conf_fill_RecipeIngredient(ConfCall *c, SoulRecipeIngredient *r);
static void conf_fill_RegistryModifierSpec(ConfCall *c, SoulRegistryModifierSpec *r);
static void conf_fill_ResourcePackSpec(ConfCall *c, SoulResourcePackSpec *r);
static void conf_fill_ScoreSpec(ConfCall *c, SoulScoreSpec *r);
static void conf_fill_Sender(ConfCall *c, SoulSender *r);
static void conf_fill_ServerLink(ConfCall *c, SoulServerLink *r);
static void conf_fill_ShownEffect(ConfCall *c, SoulShownEffect *r);
static void conf_fill_SignSpec(ConfCall *c, SoulSignSpec *r);
static void conf_fill_SlotContent(ConfCall *c, SoulSlotContent *r);
static void conf_fill_SlotItem(ConfCall *c, SoulSlotItem *r);
static void conf_fill_SoundSpec(ConfCall *c, SoulSoundSpec *r);
static void conf_fill_SpawnSpec(ConfCall *c, SoulSpawnSpec *r);
static void conf_fill_StructureTransformer(ConfCall *c, SoulStructureTransformer *r);
static void conf_fill_SubscribeSpec(ConfCall *c, SoulSubscribeSpec *r);
static void conf_fill_TabEntry(ConfCall *c, SoulTabEntry *r);
static void conf_fill_TaskSpec(ConfCall *c, SoulTaskSpec *r);
static void conf_fill_TeamSpec(ConfCall *c, SoulTeamSpec *r);
static void conf_fill_TitleSpec(ConfCall *c, SoulTitleSpec *r);
static void conf_fill_ToastSpec(ConfCall *c, SoulToastSpec *r);
static void conf_fill_TransactionSpec(ConfCall *c, SoulTransactionSpec *r);
static void conf_fill_Value(ConfCall *c, SoulValue *r);
static void conf_fill_WorldCreate(ConfCall *c, SoulWorldCreate *r);
static void conf_fill_Aabb(ConfCall *c, SoulAabb *r) {
    memset(r, 0, sizeof *r);
    r->min = conf_vec3(c);
    r->max = conf_vec3(c);
}
static void conf_fill_AccessEntry(ConfCall *c, SoulAccessEntry *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->list = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->player = conf_uuid(c);
    r->name = conf_str(c);
    r->reason = conf_str(c);
}
static void conf_fill_ActionSpec(ConfCall *c, SoulActionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->action = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->arg = (int64_t)conf_int(c, sizeof(int64_t));
    r->target = conf_uuid(c);
    r->pos = conf_pos(c);
    r->data = conf_str(c);
}
static void conf_fill_AnimationSpec(ConfCall *c, SoulAnimationSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->target = (int32_t)conf_int(c, sizeof(int32_t));
    r->amount = (int32_t)conf_int(c, sizeof(int32_t));
    r->yaw = (float)conf_float(c);
    r->data = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_AnvilState(ConfCall *c, SoulAnvilState *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->repair_item_count_cost = (int32_t)conf_int(c, sizeof(int32_t));
    r->maximum_repair_cost = (int32_t)conf_int(c, sizeof(int32_t));
    r->bypass_enchantment_level_restriction = conf_bool(c);
}
static void conf_fill_AttributeModifier(ConfCall *c, SoulAttributeModifier *r) {
    memset(r, 0, sizeof *r);
    r->id = conf_str(c);
    r->amount = (double)conf_float(c);
    r->operation = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_AudioCategorySpec(ConfCall *c, SoulAudioCategorySpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->id = conf_str(c);
    r->name = conf_str(c);
    r->description = conf_str(c);
    r->icon = conf_bytes(c);
}
static void conf_fill_AudioChannelSpec(ConfCall *c, SoulAudioChannelSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->id = conf_uuid(c);
    r->world = conf_world(c);
    r->pos = conf_vec3(c);
    r->entity = conf_uuid(c);
    r->distance = (float)conf_float(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->category = conf_str(c);
}
static void conf_fill_AudioSpec(ConfCall *c, SoulAudioSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->priority = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->distance = (double)conf_float(c);
    r->user = conf_user(c);
    r->drop = conf_drop;
    r->open = conf_cb_AudioOpenFn;
    r->update = conf_cb_AudioUpdateFn;
    r->target = conf_cb_AudioTargetFn;
    r->frame = conf_cb_AudioFrameFn;
    r->close = conf_cb_AudioCloseFn;
    r->codec_open = conf_cb_AudioCodecOpenFn;
    r->codec = conf_cb_AudioCodecFn;
    r->category = conf_cb_AudioCategoryFn;
    r->category_remove = conf_cb_AudioCategoryRemoveFn;
    r->state = conf_cb_AudioStateFn;
}
static void conf_fill_BarSpec(ConfCall *c, SoulBarSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->name = conf_text(c);
    r->progress = (float)conf_float(c);
    r->color = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->style = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_BiomeSearch(ConfCall *c, SoulBiomeSearch *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->from = conf_pos(c);
    r->biomes = conf_str(c);
    r->radius = (int32_t)conf_int(c, sizeof(int32_t));
    r->horizontal_step = (int32_t)conf_int(c, sizeof(int32_t));
    r->vertical_step = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_BlockActionSpec(ConfCall *c, SoulBlockActionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->action = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->arg = (int64_t)conf_int(c, sizeof(int64_t));
    r->target = conf_uuid(c);
    r->at = conf_pos(c);
    r->data = conf_str(c);
}
static void conf_fill_BlockBox(ConfCall *c, SoulBlockBox *r) {
    memset(r, 0, sizeof *r);
    r->min = conf_pos(c);
    r->max = conf_pos(c);
}
static void conf_fill_BlockChange(ConfCall *c, SoulBlockChange *r) {
    memset(r, 0, sizeof *r);
    r->pos = conf_pos(c);
    r->state = conf_state(c);
}
static void conf_fill_BlockUpdate(ConfCall *c, SoulBlockUpdate *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->state = conf_state(c);
    r->mode = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->force = conf_bool(c);
    r->identity = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->nbt = conf_bytes(c);
    { SoulStr *e6 = (SoulStr *)conf_alloc(c, 1 * sizeof *e6);
    e6[0] = conf_str(c);
    r->remove.ptr = e6; r->remove.len = conf_count(c, 1); }
}
static void conf_fill_BorderInfo(ConfCall *c, SoulBorderInfo *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->center_x = (double)conf_float(c);
    r->center_z = (double)conf_float(c);
    r->diameter = (double)conf_float(c);
    r->target = (double)conf_float(c);
    r->lerp_ticks = (int64_t)conf_int(c, sizeof(int64_t));
    r->damage_per_block = (double)conf_float(c);
    r->safe_zone = (double)conf_float(c);
    r->warning_blocks = (int32_t)conf_int(c, sizeof(int32_t));
    r->warning_time = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_BossBarState(ConfCall *c, SoulBossBarState *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->value = (int32_t)conf_int(c, sizeof(int32_t));
    r->max = (int32_t)conf_int(c, sizeof(int32_t));
    r->color = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->style = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->visible = conf_bool(c);
}
static void conf_fill_Broadcast(ConfCall *c, SoulBroadcast *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->range = (double)conf_float(c);
    r->except = conf_uuid(c);
}
static void conf_fill_ChatSpec(ConfCall *c, SoulChatSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->chat_type = conf_str(c);
    r->message = conf_text(c);
    r->sender = conf_text(c);
    r->target = conf_text(c);
}
static void conf_fill_ChildPlugin(ConfCall *c, SoulChildPlugin *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->id = conf_str(c);
    r->name = conf_str(c);
    r->version = conf_str(c);
    r->description = conf_str(c);
    r->authors = conf_str(c);
    r->website = conf_str(c);
    r->group = conf_str(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->sha256 = conf_str(c);
}
static void conf_fill_ChunkData(ConfCall *c, SoulChunkData *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->x = (int32_t)conf_int(c, sizeof(int32_t));
    r->z = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    { SoulChunkSection *e4 = (SoulChunkSection *)conf_alloc(c, 4 * sizeof *e4);
    r->sections.ptr = e4; r->sections.len = conf_count(c, 4); }
    r->block_entities_out = NULL;
    r->block_entities_in = conf_bytes(c);
    r->changed = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_ChunkRequestSpec(ConfCall *c, SoulChunkRequestSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->run = conf_cb_TaskFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_ClickCallbackSpec(ConfCall *c, SoulClickCallbackSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->run = conf_cb_ClickCallbackFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
    r->uses = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->ttl_seconds = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->player = conf_uuid(c);
}
static void conf_fill_ClientBorder(ConfCall *c, SoulClientBorder *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->center_x = (double)conf_float(c);
    r->center_z = (double)conf_float(c);
    r->diameter = (double)conf_float(c);
    r->target = (double)conf_float(c);
    r->lerp_ticks = (int64_t)conf_int(c, sizeof(int64_t));
    r->warning_blocks = (int32_t)conf_int(c, sizeof(int32_t));
    r->warning_time = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_ClockInfo(ConfCall *c, SoulClockInfo *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->total_ticks = (int64_t)conf_int(c, sizeof(int64_t));
    r->rate = (float)conf_float(c);
    r->paused = conf_bool(c);
}
static void conf_fill_CommandNode(ConfCall *c, SoulCommandNode *r) {
    memset(r, 0, sizeof *r);
    r->parent = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->name = conf_str(c);
    r->arg_type = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->has_min = conf_bool(c);
    r->min = (double)conf_float(c);
    r->has_max = conf_bool(c);
    r->max = (double)conf_float(c);
    r->level = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->permission = conf_str(c);
    r->executes = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->suggests = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_CommandSpec(ConfCall *c, SoulCommandSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    { SoulCommandNode *e1 = (SoulCommandNode *)conf_alloc(c, 1 * sizeof *e1);
    conf_fill_CommandNode(c, &e1[0]);
    r->nodes.ptr = e1; r->nodes.len = conf_count(c, 1); }
    r->execute = conf_cb_CommandFn;
    r->suggest = conf_cb_SuggestFn;
    r->user = conf_user(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    { SoulStr *e8 = (SoulStr *)conf_alloc(c, 1 * sizeof *e8);
    e8[0] = conf_str(c);
    r->registries.ptr = e8; r->registries.len = conf_count(c, 1); }
}
static void conf_fill_ContextGoalSpec(ConfCall *c, SoulContextGoalSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->priority = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->target = conf_bool(c);
    r->key = conf_key(c);
    r->can_use = conf_cb_ContextGoalCheckFn;
    r->can_continue = conf_cb_ContextGoalCheckFn;
    r->start = conf_cb_ContextGoalFn;
    r->stop = conf_cb_ContextGoalFn;
    r->tick = conf_cb_ContextGoalTickFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_DamageSpec(ConfCall *c, SoulDamageSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = conf_key(c);
    r->causing = conf_uuid(c);
    r->direct = conf_uuid(c);
    r->has_pos = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->pos = conf_vec3(c);
}
static void conf_fill_DataValue(ConfCall *c, SoulDataValue *r) {
    memset(r, 0, sizeof *r);
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->bytes = conf_bytes(c);
}
static void conf_fill_DensityFunctionSpec(ConfCall *c, SoulDensityFunctionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->name = conf_str(c);
    r->user = conf_user(c);
    r->create = conf_cb_DensityCreateFn;
    r->destroy = conf_cb_DensityDestroyFn;
    r->sample = conf_cb_DensitySampleFn;
}
static void conf_fill_EconomySpec(ConfCall *c, SoulEconomySpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->priority = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->fractional_digits = (int32_t)conf_int(c, sizeof(int32_t));
    r->user = conf_user(c);
    r->drop = conf_drop;
    r->has_account = conf_cb_EconomyHasFn;
    r->create_account = conf_cb_EconomyCreateFn;
    r->balance = conf_cb_EconomyBalanceFn;
    r->change = conf_cb_EconomyChangeFn;
    r->text = conf_cb_EconomyTextFn;
}
static void conf_fill_EffectSpec(ConfCall *c, SoulEffectSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->effect = conf_key(c);
    r->duration_ticks = (int32_t)conf_int(c, sizeof(int32_t));
    r->amplifier = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_EntityBarState(ConfCall *c, SoulEntityBarState *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->progress = (float)conf_float(c);
    r->color = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->style = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->visible = conf_bool(c);
}
static void conf_fill_EquipmentItem(ConfCall *c, SoulEquipmentItem *r) {
    memset(r, 0, sizeof *r);
    r->slot = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->stack = conf_stack(c);
}
static void conf_fill_ExplosionSpec(ConfCall *c, SoulExplosionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->center = conf_vec3(c);
    r->radius = (float)conf_float(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->source = conf_uuid(c);
}
static void conf_fill_FakeEntitySpec(ConfCall *c, SoulFakeEntitySpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = conf_key(c);
    r->uuid = conf_uuid(c);
    conf_fill_Location(c, &r->at);
    r->nbt = conf_bytes(c);
    r->range = (double)conf_float(c);
}
static void conf_fill_FakePlayerSpec(ConfCall *c, SoulFakePlayerSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->id = conf_uuid(c);
    r->name = conf_str(c);
    r->properties = conf_str(c);
    conf_fill_Location(c, &r->at);
    r->view_distance = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_FeatureSpec(ConfCall *c, SoulFeatureSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->feature = conf_str(c);
    r->origin = conf_pos(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->seed = (int64_t)conf_int(c, sizeof(int64_t));
}
static void conf_fill_GenChunk(ConfCall *c, SoulGenChunk *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->x = (int32_t)conf_int(c, sizeof(int32_t));
    r->z = (int32_t)conf_int(c, sizeof(int32_t));
    r->radius = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->min_y = (int32_t)conf_int(c, sizeof(int32_t));
    r->height = (uint32_t)conf_uint(c, sizeof(uint32_t));
    { uint32_t *e6 = (uint32_t *)conf_alloc(c, 4 * sizeof *e6);
    r->blocks.ptr = e6; r->blocks.len = conf_count(c, 4); }
    { uint32_t *e8 = (uint32_t *)conf_alloc(c, 4 * sizeof *e8);
    r->biomes.ptr = e8; r->biomes.len = conf_count(c, 4); }
    { SoulBlockBox *e10 = (SoulBlockBox *)conf_alloc(c, 1 * sizeof *e10);
    conf_fill_BlockBox(c, &e10[0]);
    r->structures.ptr = e10; r->structures.len = conf_count(c, 1); }
}
static void conf_fill_GeneratorSpec(ConfCall *c, SoulGeneratorSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->name = conf_str(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->user = conf_user(c);
    r->create = conf_cb_GeneratorCreateFn;
    r->destroy = conf_cb_GeneratorDestroyFn;
    r->steps = conf_cb_GeneratorStepsFn;
    r->run_step = conf_cb_GeneratorStepFn;
    r->biomes = conf_cb_GeneratorBiomesFn;
    r->populate = conf_cb_GeneratorPopulateFn;
    r->populate_with_data = conf_cb_GeneratorPopulateDataFn;
    r->densities = conf_cb_GeneratorDensitiesFn;
    r->features = conf_cb_GeneratorFeaturesFn;
    r->spawn = conf_cb_GeneratorSpawnFn;
    r->feature_factors = conf_cb_GeneratorFeatureFactorsFn;
    r->carvers = conf_cb_GeneratorCarversFn;
}
static void conf_fill_GoalSpec(ConfCall *c, SoulGoalSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->priority = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->target = conf_bool(c);
    r->can_use = conf_cb_GoalCheckFn;
    r->can_continue = conf_cb_GoalCheckFn;
    r->start = conf_cb_GoalFn;
    r->stop = conf_cb_GoalFn;
    r->tick = conf_cb_GoalTickFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_GroupsListener(ConfCall *c, SoulGroupsListener *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->user = conf_user(c);
    r->drop = conf_drop;
    r->changed = conf_cb_GroupsChangedFn;
}
static void conf_fill_GroupsSpec(ConfCall *c, SoulGroupsSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->priority = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->user = conf_user(c);
    r->drop = conf_drop;
    r->list = conf_cb_GroupsListFn;
    r->value = conf_cb_GroupsValueFn;
}
static void conf_fill_HangReport(ConfCall *c, SoulHangReport *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->write = conf_cb_HangReportFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_Holder(ConfCall *c, SoulHolder *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->entity = conf_uuid(c);
    r->pos = conf_pos(c);
    r->world = conf_world(c);
    r->container = (uint64_t)conf_uint(c, sizeof(uint64_t));
}
static void conf_fill_HostedPlugin(ConfCall *c, SoulHostedPlugin *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->enabled = conf_bool(c);
    r->group = conf_str(c);
    r->name = conf_str(c);
    r->version = conf_str(c);
    r->description = conf_str(c);
    r->authors = conf_str(c);
    r->website = conf_str(c);
}
static void conf_fill_HttpSpec(ConfCall *c, SoulHttpSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->run = conf_cb_HttpFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_LevelEventSpec(ConfCall *c, SoulLevelEventSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->pos = conf_pos(c);
    r->event = (int32_t)conf_int(c, sizeof(int32_t));
    r->data = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_Location(ConfCall *c, SoulLocation *r) {
    memset(r, 0, sizeof *r);
    r->world = conf_world(c);
    r->pos = conf_vec3(c);
    r->yaw = (float)conf_float(c);
    r->pitch = (float)conf_float(c);
}
static void conf_fill_LookSpec(ConfCall *c, SoulLookSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->anchor = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->pos = conf_vec3(c);
    r->entity = (int32_t)conf_int(c, sizeof(int32_t));
    r->entity_anchor = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_LootParams(ConfCall *c, SoulLootParams *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->origin = conf_vec3(c);
    r->entity = conf_uuid(c);
    r->killer = conf_uuid(c);
    r->luck = (float)conf_float(c);
    r->seed = (int64_t)conf_int(c, sizeof(int64_t));
}
static void conf_fill_MapCursor(ConfCall *c, SoulMapCursor *r) {
    memset(r, 0, sizeof *r);
    r->kind = conf_key(c);
    r->x = (int32_t)conf_int(c, sizeof(int32_t));
    r->z = (int32_t)conf_int(c, sizeof(int32_t));
    r->rotation = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->name = conf_text(c);
}
static void conf_fill_MapInfo(ConfCall *c, SoulMapInfo *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->scale = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->center_x = (int32_t)conf_int(c, sizeof(int32_t));
    r->center_z = (int32_t)conf_int(c, sizeof(int32_t));
    r->dimension = conf_key(c);
}
static void conf_fill_MapUpdate(ConfCall *c, SoulMapUpdate *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->scale = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->x = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->z = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->width = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->height = (uint32_t)conf_uint(c, sizeof(uint32_t));
    { uint8_t *e7 = (uint8_t *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = (uint8_t)conf_uint(c, sizeof(uint8_t));
    r->colors.ptr = e7; r->colors.len = conf_count(c, 1); }
    { SoulMapCursor *e10 = (SoulMapCursor *)conf_alloc(c, 1 * sizeof *e10);
    conf_fill_MapCursor(c, &e10[0]);
    r->cursors.ptr = e10; r->cursors.len = conf_count(c, 1); }
}
static void conf_fill_MenuSpec(ConfCall *c, SoulMenuSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->menu_type = conf_str(c);
    r->title = conf_text(c);
    { SoulSlotItem *e3 = (SoulSlotItem *)conf_alloc(c, 1 * sizeof *e3);
    conf_fill_SlotItem(c, &e3[0]);
    r->items.ptr = e3; r->items.len = conf_count(c, 1); }
    r->container = (uint64_t)conf_uint(c, sizeof(uint64_t));
    r->bound = conf_bool(c);
    r->block = conf_pos(c);
    r->offers = conf_str(c);
}
static void conf_fill_MenuTarget(ConfCall *c, SoulMenuTarget *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->world = conf_world(c);
    r->entity = conf_uuid(c);
    r->pos = conf_pos(c);
    r->other = conf_pos(c);
    r->first = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->second = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->reachable = conf_bool(c);
    r->session = (uint64_t)conf_uint(c, sizeof(uint64_t));
}
static void conf_fill_MerchantOffer(ConfCall *c, SoulMerchantOffer *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->uses = (int32_t)conf_int(c, sizeof(int32_t));
    r->buy = conf_stack(c);
    r->buy_b = conf_stack(c);
    r->sell = conf_stack(c);
    r->max_uses = (int32_t)conf_int(c, sizeof(int32_t));
    r->xp = (int32_t)conf_int(c, sizeof(int32_t));
    r->price_multiplier = (float)conf_float(c);
    r->demand = (int32_t)conf_int(c, sizeof(int32_t));
    r->special_price = (int32_t)conf_int(c, sizeof(int32_t));
    r->reward_exp = conf_bool(c);
}
static void conf_fill_MoveQuery(ConfCall *c, SoulMoveQuery *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    conf_fill_Aabb(c, &r->bounds);
    r->movement = conf_vec3(c);
    r->step_height = (float)conf_float(c);
}
static void conf_fill_NpcSpec(ConfCall *c, SoulNpcSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = conf_key(c);
    r->pos = conf_vec3(c);
    r->yaw = (float)conf_float(c);
    r->pitch = (float)conf_float(c);
    r->uuid = conf_uuid(c);
    r->name = conf_str(c);
    r->properties = conf_str(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_ObjectiveSpec(ConfCall *c, SoulObjectiveSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->name = conf_str(c);
    r->display = conf_text(c);
    r->render_type = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->number_format = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->format_value = conf_text(c);
}
static void conf_fill_Owner(ConfCall *c, SoulOwner *r) {
    memset(r, 0, sizeof *r);
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->world = conf_world(c);
    r->pos = conf_pos(c);
    r->entity = conf_uuid(c);
}
static void conf_fill_PacketSpec(ConfCall *c, SoulPacketSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->direction = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->state = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->id = (int32_t)conf_int(c, sizeof(int32_t));
    r->priority = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->run = conf_cb_PacketFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
    r->filter = conf_bytes(c);
}
static void conf_fill_ParticleSpec(ConfCall *c, SoulParticleSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->particle = conf_str(c);
    r->pos = conf_vec3(c);
    r->delta = conf_vec3(c);
    r->speed = (float)conf_float(c);
    r->count = (int32_t)conf_int(c, sizeof(int32_t));
    r->force = conf_bool(c);
}
static void conf_fill_PatternKey(ConfCall *c, SoulPatternKey *r) {
    memset(r, 0, sizeof *r);
    r->symbol = (uint32_t)conf_uint(c, sizeof(uint32_t));
    conf_fill_RecipeIngredient(c, &r->ingredient);
}
static void conf_fill_PlaceSpec(ConfCall *c, SoulPlaceSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->pos = conf_pos(c);
    r->rotation = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->mirror = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->integrity = (float)conf_float(c);
    r->seed = (int64_t)conf_int(c, sizeof(int64_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->palette = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_PlaceholderSpec(ConfCall *c, SoulPlaceholderSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->priority = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->namespace = conf_str(c);
    r->user = conf_user(c);
    r->drop = conf_drop;
    r->resolve = conf_cb_PlaceholderFn;
}
static void conf_fill_PlayerDataSpec(ConfCall *c, SoulPlayerDataSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->user = conf_user(c);
    r->open = conf_cb_PlayerDataOpenFn;
    r->read = conf_cb_PlayerDataReadFn;
    r->write = conf_cb_PlayerDataWriteFn;
    r->known = conf_cb_PlayerDataKnownFn;
    r->close = conf_cb_PlayerDataCloseFn;
}
static void conf_fill_PopulatorSpec(ConfCall *c, SoulPopulatorSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->stage = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->user = conf_user(c);
    r->populate = conf_cb_PopulateFn;
}
static void conf_fill_ProtectionQuery(ConfCall *c, SoulProtectionQuery *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->action = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->player = conf_uuid(c);
    r->world = conf_world(c);
    r->pos = conf_pos(c);
    r->target = conf_uuid(c);
}
static void conf_fill_ProtectionSpec(ConfCall *c, SoulProtectionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->priority = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->user = conf_user(c);
    r->drop = conf_drop;
    r->check = conf_cb_ProtectionFn;
}
static void conf_fill_RaySpec(ConfCall *c, SoulRaySpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->from = conf_vec3(c);
    r->to = conf_vec3(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->ignore = conf_uuid(c);
}
static void conf_fill_Recipe(ConfCall *c, SoulRecipe *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->key = conf_str(c);
    r->recipe_type = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->category = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->group = conf_str(c);
    r->result = conf_stack(c);
    { SoulStr *e6 = (SoulStr *)conf_alloc(c, 1 * sizeof *e6);
    e6[0] = conf_str(c);
    r->pattern.ptr = e6; r->pattern.len = conf_count(c, 1); }
    { SoulPatternKey *e9 = (SoulPatternKey *)conf_alloc(c, 1 * sizeof *e9);
    conf_fill_PatternKey(c, &e9[0]);
    r->keys.ptr = e9; r->keys.len = conf_count(c, 1); }
    { SoulRecipeIngredient *e12 = (SoulRecipeIngredient *)conf_alloc(c, 1 * sizeof *e12);
    conf_fill_RecipeIngredient(c, &e12[0]);
    r->ingredients.ptr = e12; r->ingredients.len = conf_count(c, 1); }
    r->experience = (float)conf_float(c);
    r->cooking_time = (int32_t)conf_int(c, sizeof(int32_t));
    r->show_notification = conf_bool(c);
    r->trim_pattern = conf_str(c);
}
static void conf_fill_RecipeChoice(ConfCall *c, SoulRecipeChoice *r) {
    memset(r, 0, sizeof *r);
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->key = conf_str(c);
}
static void conf_fill_RecipeIngredient(ConfCall *c, SoulRecipeIngredient *r) {
    memset(r, 0, sizeof *r);
    { SoulRecipeChoice *e0 = (SoulRecipeChoice *)conf_alloc(c, 1 * sizeof *e0);
    conf_fill_RecipeChoice(c, &e0[0]);
    r->choices.ptr = e0; r->choices.len = conf_count(c, 1); }
}
static void conf_fill_RegistryModifierSpec(ConfCall *c, SoulRegistryModifierSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->registry = conf_str(c);
    r->entry = conf_str(c);
    r->run = conf_cb_RegistryEntryFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_ResourcePackSpec(ConfCall *c, SoulResourcePackSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->id = conf_uuid(c);
    r->url = conf_str(c);
    r->hash = conf_str(c);
    r->prompt = conf_text(c);
    r->required = conf_bool(c);
}
static void conf_fill_ScoreSpec(ConfCall *c, SoulScoreSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->value = (int32_t)conf_int(c, sizeof(int32_t));
    r->display = conf_text(c);
    r->number_format = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->format_value = conf_text(c);
}
static void conf_fill_Sender(ConfCall *c, SoulSender *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->entity = conf_uuid(c);
    r->world = conf_world(c);
    r->pos = conf_vec3(c);
    r->answer = (uint64_t)conf_uint(c, sizeof(uint64_t));
}
static void conf_fill_ServerLink(ConfCall *c, SoulServerLink *r) {
    memset(r, 0, sizeof *r);
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->label = conf_text(c);
    r->url = conf_str(c);
}
static void conf_fill_ShownEffect(ConfCall *c, SoulShownEffect *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->effect = conf_key(c);
    r->amplifier = (int32_t)conf_int(c, sizeof(int32_t));
    r->duration = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_SignSpec(ConfCall *c, SoulSignSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    { SoulText *e1 = (SoulText *)conf_alloc(c, 1 * sizeof *e1);
    e1[0] = conf_text(c);
    r->front.ptr = e1; r->front.len = conf_count(c, 1); }
    { SoulText *e4 = (SoulText *)conf_alloc(c, 1 * sizeof *e4);
    e4[0] = conf_text(c);
    r->back.ptr = e4; r->back.len = conf_count(c, 1); }
    r->color = conf_str(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_SlotContent(ConfCall *c, SoulSlotContent *r) {
    memset(r, 0, sizeof *r);
    r->item = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->count = (int32_t)conf_int(c, sizeof(int32_t));
    r->stack = conf_stack(c);
}
static void conf_fill_SlotItem(ConfCall *c, SoulSlotItem *r) {
    memset(r, 0, sizeof *r);
    r->slot = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->stack = conf_stack(c);
}
static void conf_fill_SoundSpec(ConfCall *c, SoulSoundSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->sound = conf_str(c);
    r->source = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->pos = conf_vec3(c);
    r->volume = (float)conf_float(c);
    r->pitch = (float)conf_float(c);
    r->seed = (int64_t)conf_int(c, sizeof(int64_t));
}
static void conf_fill_SpawnSpec(ConfCall *c, SoulSpawnSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = conf_key(c);
    r->pos = conf_vec3(c);
    r->yaw = (float)conf_float(c);
    r->pitch = (float)conf_float(c);
    r->nbt = conf_str(c);
}
static void conf_fill_StructureTransformer(ConfCall *c, SoulStructureTransformer *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->user = conf_user(c);
    r->block = conf_cb_TransformBlockFn;
    r->entity = conf_cb_TransformEntityFn;
    r->drop = conf_drop;
}
static void conf_fill_SubscribeSpec(ConfCall *c, SoulSubscribeSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->priority = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->run = conf_cb_EventFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_TabEntry(ConfCall *c, SoulTabEntry *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->uuid = conf_uuid(c);
    r->name = conf_str(c);
    r->properties = conf_str(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->latency = (int32_t)conf_int(c, sizeof(int32_t));
    r->game_mode = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->display_name = conf_text(c);
    r->order = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_TaskSpec(ConfCall *c, SoulTaskSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    conf_fill_Owner(c, &r->owner);
    r->delay_ticks = (uint64_t)conf_uint(c, sizeof(uint64_t));
    r->period_ticks = (uint64_t)conf_uint(c, sizeof(uint64_t));
    r->run = conf_cb_TaskFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
    r->retired = conf_cb_TaskFn;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_TeamSpec(ConfCall *c, SoulTeamSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->name = conf_str(c);
    r->display = conf_text(c);
    r->prefix = conf_text(c);
    r->suffix = conf_text(c);
    r->color = conf_str(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->nametag_visibility = conf_str(c);
    r->death_message_visibility = conf_str(c);
    r->collision_rule = conf_str(c);
}
static void conf_fill_TitleSpec(ConfCall *c, SoulTitleSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->title = conf_text(c);
    r->subtitle = conf_text(c);
    r->fade_in_ticks = (int32_t)conf_int(c, sizeof(int32_t));
    r->stay_ticks = (int32_t)conf_int(c, sizeof(int32_t));
    r->fade_out_ticks = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_ToastSpec(ConfCall *c, SoulToastSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->icon = conf_stack(c);
    r->title = conf_text(c);
    r->frame = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_TransactionSpec(ConfCall *c, SoulTransactionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->run = conf_cb_TransactionFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_Value(ConfCall *c, SoulValue *r) {
    memset(r, 0, sizeof *r);
    r->tag = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->i = (int64_t)conf_int(c, sizeof(int64_t));
    r->f = (double)conf_float(c);
    r->v = conf_vec3(c);
    r->uuid = conf_uuid(c);
    r->key = conf_key(c);
    r->text = conf_str(c);
}
static void conf_fill_WorldCreate(ConfCall *c, SoulWorldCreate *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->name = conf_str(c);
    r->environment = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->generator = conf_str(c);
    r->seed = (int64_t)conf_int(c, sizeof(int64_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->dimension_type = conf_str(c);
    r->spawn = conf_vec3(c);
    r->spawn_yaw = (float)conf_float(c);
}

/* One case per function. */
static SoulStatus conf_call_Lifecycle_data_dir(ConfCall *c, const void *table) {
    const SoulLifecycle *t = (const SoulLifecycle *)table;
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->data_dir(c->plugin, out));
}

static SoulStatus conf_call_Lifecycle_plugins(ConfCall *c, const void *table) {
    const SoulLifecycle *t = (const SoulLifecycle *)table;
    SoulListSink_PluginEntry sink = {(uint32_t)sizeof sink, c, conf_push_PluginEntry};
    const SoulListSink_PluginEntry *out = &sink;
    return conf_done(c, t->plugins(c->plugin, out));
}

static SoulStatus conf_call_Lifecycle_provide_service(ConfCall *c, const void *table) {
    const SoulLifecycle *t = (const SoulLifecycle *)table;
    SoulStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const void *a3;
    a3 = conf_pointer(c);
    return conf_done(c, t->provide_service(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Lifecycle_withdraw_service(ConfCall *c, const void *table) {
    const SoulLifecycle *t = (const SoulLifecycle *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->withdraw_service(c->plugin, a1));
}

static SoulStatus conf_call_Lifecycle_find_service(ConfCall *c, const void *table) {
    const SoulLifecycle *t = (const SoulLifecycle *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulServiceInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulServiceInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->find_service(c->plugin, a1, out));
}

static SoulStatus conf_call_Lifecycle_keep_awake(ConfCall *c, const void *table) {
    const SoulLifecycle *t = (const SoulLifecycle *)table;
    SoulBool a1;
    a1 = conf_bool(c);
    return conf_done(c, t->keep_awake(c->plugin, a1));
}

static SoulStatus conf_call_Data_config_load(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->config_load(c->plugin, a1));
}

static SoulStatus conf_call_Data_config_string(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->config_string(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_config_int(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { int64_t v; uint8_t canary[CONF_CANARY]; } o;
    int64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->config_int(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_config_float(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { double v; uint8_t canary[CONF_CANARY]; } o;
    double *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->config_float(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_config_bool(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->config_bool(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_config_toml(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->config_toml(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_config_set(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->config_set(c->plugin, a1, a2));
}

static SoulStatus conf_call_Data_config_save(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    return conf_done(c, t->config_save(c->plugin));
}

static SoulStatus conf_call_Data_server_rule(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->server_rule(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_key(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulKey v; uint8_t canary[CONF_CANARY]; } o;
    SoulKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->key(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_key_name(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulKey a1;
    a1 = conf_key(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->key_name(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_registry_entries(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->registry_entries(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_registry_entry(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->registry_entry(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Data_registry_tags(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->registry_tags(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_tag_entries(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->tag_entries(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Data_data_pack_dir(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->data_pack_dir(c->plugin, out));
}

static SoulStatus conf_call_Data_data_packs(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->data_packs(c->plugin, out));
}

static SoulStatus conf_call_Data_block_type(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulKey a1;
    a1 = conf_key(c);
    struct { SoulBlockTypeInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulBlockTypeInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->block_type(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_item_type(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulKey a1;
    a1 = conf_key(c);
    struct { SoulItemTypeInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemTypeInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->item_type(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_block_state_info(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulBlockState a1;
    a1 = conf_state(c);
    struct { SoulBlockStateInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulBlockStateInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->block_state_info(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_entity_type(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulKey a1;
    a1 = conf_key(c);
    struct { SoulEntityTypeInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulEntityTypeInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->entity_type(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_attribute(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulKey a1;
    a1 = conf_key(c);
    struct { SoulAttributeInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulAttributeInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->attribute(c->plugin, a1, out));
}

static SoulStatus conf_call_Data_modify_registry(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    const SoulRegistryModifierSpec *a1;
    { SoulRegistryModifierSpec *p1 = (SoulRegistryModifierSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_RegistryModifierSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->modify_registry(c->plugin, a1));
}

static SoulStatus conf_call_Data_game(ConfCall *c, const void *table) {
    const SoulData *t = (const SoulData *)table;
    SoulListSink_GameInfo sink = {(uint32_t)sizeof sink, c, conf_push_GameInfo};
    const SoulListSink_GameInfo *out = &sink;
    return conf_done(c, t->game(c->plugin, out));
}

static SoulStatus conf_call_Events_subscribe(ConfCall *c, const void *table) {
    const SoulEvents *t = (const SoulEvents *)table;
    const SoulSubscribeSpec *a1;
    { SoulSubscribeSpec *p1 = (SoulSubscribeSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_SubscribeSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->subscribe(c->plugin, a1, out));
}

static SoulStatus conf_call_Events_unsubscribe(ConfCall *c, const void *table) {
    const SoulEvents *t = (const SoulEvents *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->unsubscribe(c->plugin, a1));
}

static SoulStatus conf_call_Events_kind_of(ConfCall *c, const void *table) {
    const SoulEvents *t = (const SoulEvents *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->kind_of(c->plugin, a1, out));
}

static SoulStatus conf_call_Events_fire(ConfCall *c, const void *table) {
    const SoulEvents *t = (const SoulEvents *)table;
    SoulContext *a1;
    a1 = conf_ctx(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulBytes a3;
    a3 = conf_bytes(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->fire(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Events_fired_kinds(ConfCall *c, const void *table) {
    const SoulEvents *t = (const SoulEvents *)table;
    SoulListSink_u32 sink = {(uint32_t)sizeof sink, c, conf_push_u32};
    const SoulListSink_u32 *out = &sink;
    return conf_done(c, t->fired_kinds(c->plugin, out));
}

static SoulStatus conf_call_Events_take_stages(ConfCall *c, const void *table) {
    const SoulEvents *t = (const SoulEvents *)table;
    SoulContext *a1;
    a1 = conf_ctx(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->take_stages(c->plugin, a1, out));
}

static SoulStatus conf_call_Events_fire_voice(ConfCall *c, const void *table) {
    const SoulEvents *t = (const SoulEvents *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulBool a3;
    a3 = conf_bool(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->fire_voice(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Events_set_armed(ConfCall *c, const void *table) {
    const SoulEvents *t = (const SoulEvents *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->set_armed(c->plugin, a1, a2));
}

static SoulStatus conf_call_Commands_add(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    const SoulCommandSpec *a1;
    { SoulCommandSpec *p1 = (SoulCommandSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_CommandSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->add(c->plugin, a1));
}

static SoulStatus conf_call_Commands_run_console(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->run_console(c->plugin, a1));
}

static SoulStatus conf_call_Commands_update(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->update(c->plugin, a1));
}

static SoulStatus conf_call_Commands_register_permission(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->register_permission(c->plugin, a1, a2));
}

static SoulStatus conf_call_Commands_has_permission(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->has_permission(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Commands_run(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulSender *a2;
    { SoulSender *p3 = (SoulSender *)conf_alloc(c, sizeof *p3);
    conf_fill_Sender(c, &(*p3));
    a2 = p3; }
    SoulStr a3;
    a3 = conf_str(c);
    struct { SoulCommandResult v; uint8_t canary[CONF_CANARY]; } o;
    SoulCommandResult *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->run(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Commands_server_commands(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulListSink_ServerCommand sink = {(uint32_t)sizeof sink, c, conf_push_ServerCommand};
    const SoulListSink_ServerCommand *out = &sink;
    return conf_done(c, t->server_commands(c->plugin, out));
}

static SoulStatus conf_call_Commands_grant(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulBool a3;
    a3 = conf_bool(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->grant(c->plugin, a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Commands_revoke(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->revoke(c->plugin, a1));
}

static SoulStatus conf_call_Commands_remove(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->remove(c->plugin, a1, out));
}

static SoulStatus conf_call_Commands_storage(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulStr a1;
    a1 = conf_str(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->storage(c->plugin, a1, out));
}

static SoulStatus conf_call_Commands_set_storage(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->set_storage(c->plugin, a1, a2));
}

static SoulStatus conf_call_Commands_storage_keys(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->storage_keys(c->plugin, out));
}

static SoulStatus conf_call_Commands_answer(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->answer(c->plugin, a1, a2));
}

static SoulStatus conf_call_Commands_hold_answer(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->hold_answer(c->plugin, a1, out));
}

static SoulStatus conf_call_Commands_release_answer(ConfCall *c, const void *table) {
    const SoulCommands *t = (const SoulCommands *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release_answer(c->plugin, a1));
}

static SoulStatus conf_call_Players_online(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->online(c->plugin, out));
}

static SoulStatus conf_call_Players_find(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->find(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_name(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->name(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_info(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulPlayerInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulPlayerInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->info(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_client(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_ClientInfo sink = {(uint32_t)sizeof sink, c, conf_push_ClientInfo};
    const SoulListSink_ClientInfo *out = &sink;
    return conf_done(c, t->client(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_send_message(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->send_message(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_send_action_bar(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->send_action_bar(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_send_title(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulTitleSpec *a2;
    { SoulTitleSpec *p3 = (SoulTitleSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_TitleSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->send_title(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_set_tab_list(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    SoulText a3;
    a3 = conf_text(c);
    return conf_done(c, t->set_tab_list(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Players_play_sound(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulSoundSpec *a2;
    { SoulSoundSpec *p3 = (SoulSoundSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_SoundSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->play_sound(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_stop_sound(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->stop_sound(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Players_spawn_particle(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulParticleSpec *a2;
    { SoulParticleSpec *p3 = (SoulParticleSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ParticleSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->spawn_particle(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_kick(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->kick(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_transfer(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->transfer(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Players_move_to(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulLocation *a2;
    { SoulLocation *p3 = (SoulLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->move_to(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_saved_data(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->saved_data(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_save_data(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->save_data(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_state(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulPlayerState v; uint8_t canary[CONF_CANARY]; } o;
    SoulPlayerState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->state(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Players_statistic(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->statistic(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Players_set_statistic(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_statistic(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Players_advancement_done(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->advancement_done(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Players_set_advancement(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    SoulBool a4;
    a4 = conf_bool(c);
    return conf_done(c, t->set_advancement(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_Players_set_entity_hidden(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->set_entity_hidden(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Players_show_dialog(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->show_dialog(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Players_clear_dialog(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->clear_dialog(conf_ctx(c), a1));
}

static SoulStatus conf_call_Players_chat(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->chat(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Players_send_block_changes(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItems_BlockChange a2;
    { SoulBlockChange *e3 = (SoulBlockChange *)conf_alloc(c, 1 * sizeof *e3);
    conf_fill_BlockChange(c, &e3[0]);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    return conf_done(c, t->send_block_changes(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_send_sign(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    const SoulSignSpec *a3;
    { SoulSignSpec *p5 = (SoulSignSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_SignSpec(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->send_sign(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Players_send_equipment(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulItems_EquipmentItem a3;
    { SoulEquipmentItem *e5 = (SoulEquipmentItem *)conf_alloc(c, 1 * sizeof *e5);
    conf_fill_EquipmentItem(c, &e5[0]);
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    return conf_done(c, t->send_equipment(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Players_push_resource_pack(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulResourcePackSpec *a2;
    { SoulResourcePackSpec *p3 = (SoulResourcePackSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ResourcePackSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->push_resource_pack(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_pop_resource_pack(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->pop_resource_pack(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Players_set_list_name(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_list_name(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_set_list_order(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_list_order(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_cooldown(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->cooldown(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Players_set_cooldown(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_cooldown(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Players_open_book(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItemStack a2;
    a2 = conf_stack(c);
    return conf_done(c, t->open_book(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Players_open_sign(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->open_sign(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Players_play_times(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulPlayTimes v; uint8_t canary[CONF_CANARY]; } o;
    SoulPlayTimes *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->play_times(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_set_profile(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->set_profile(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Players_open_merchant(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->open_merchant(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Players_sent_chunks(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_i64 sink = {(uint32_t)sizeof sink, c, conf_push_i64};
    const SoulListSink_i64 *out = &sink;
    return conf_done(c, t->sent_chunks(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Players_position(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulPlayerPosition v; uint8_t canary[CONF_CANARY]; } o;
    SoulPlayerPosition *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->position(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_positions(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulListSink_PlayerPosition sink = {(uint32_t)sizeof sink, c, conf_push_PlayerPosition};
    const SoulListSink_PlayerPosition *out = &sink;
    return conf_done(c, t->positions(c->plugin, out));
}

static SoulStatus conf_call_Players_set_display_name(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_display_name(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_profile_properties(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->profile_properties(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_load_data(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->load_data(conf_ctx(c), a1));
}

static SoulStatus conf_call_Players_refresh(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->refresh(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Players_save_live(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->save_live(conf_ctx(c), a1));
}

static SoulStatus conf_call_Players_known(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulListSink_KnownPlayer sink = {(uint32_t)sizeof sink, c, conf_push_KnownPlayer};
    const SoulListSink_KnownPlayer *out = &sink;
    return conf_done(c, t->known(c->plugin, out));
}

static SoulStatus conf_call_Players_send_chat(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulChatSpec *a2;
    { SoulChatSpec *p3 = (SoulChatSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ChatSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->send_chat(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_delete_chat(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->delete_chat(c->plugin, a1, a2));
}

static SoulStatus conf_call_Players_resend_inventory(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->resend_inventory(conf_ctx(c), a1));
}

static SoulStatus conf_call_Players_request_respawn(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->request_respawn(conf_ctx(c), a1));
}

static SoulStatus conf_call_Players_spectator_target(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spectator_target(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Players_move_now(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulLocation *a2;
    { SoulLocation *p3 = (SoulLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->move_now(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Players_hidden_by_default(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->hidden_by_default(c->plugin, out));
}

static SoulStatus conf_call_Players_item_use_hand(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->item_use_hand(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_find_known(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulListSink_KnownPlayer sink = {(uint32_t)sizeof sink, c, conf_push_KnownPlayer};
    const SoulListSink_KnownPlayer *out = &sink;
    return conf_done(c, t->find_known(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_lookup_profile(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->lookup_profile(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Players_click_callback(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    const SoulClickCallbackSpec *a1;
    { SoulClickCallbackSpec *p1 = (SoulClickCallbackSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_ClickCallbackSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->click_callback(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_display_name(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->display_name(c->plugin, a1, out));
}

static SoulStatus conf_call_Players_list_name(ConfCall *c, const void *table) {
    const SoulPlayers *t = (const SoulPlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->list_name(c->plugin, a1, out));
}

static SoulStatus conf_call_Scoreboard_objective_add(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulText a3;
    a3 = conf_text(c);
    return conf_done(c, t->objective_add(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Scoreboard_objective_remove(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->objective_remove(c->plugin, a1));
}

static SoulStatus conf_call_Scoreboard_objective_display(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->objective_display(c->plugin, a1, a2));
}

static SoulStatus conf_call_Scoreboard_score(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->score(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Scoreboard_score_set(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->score_set(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Scoreboard_score_reset(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->score_reset(c->plugin, a1, a2));
}

static SoulStatus conf_call_Scoreboard_team_add(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->team_add(c->plugin, a1));
}

static SoulStatus conf_call_Scoreboard_team_remove(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->team_remove(c->plugin, a1));
}

static SoulStatus conf_call_Scoreboard_team_join(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->team_join(c->plugin, a1, a2));
}

static SoulStatus conf_call_Scoreboard_team_leave(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->team_leave(c->plugin, a1));
}

static SoulStatus conf_call_Scoreboard_team_set(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->team_set(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Scoreboard_team_of(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->team_of(c->plugin, a1, out));
}

static SoulStatus conf_call_Scoreboard_teams(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->teams(c->plugin, out));
}

static SoulStatus conf_call_Scoreboard_team(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulListSink_TeamInfo sink = {(uint32_t)sizeof sink, c, conf_push_TeamInfo};
    const SoulListSink_TeamInfo *out = &sink;
    return conf_done(c, t->team(c->plugin, a1, out));
}

static SoulStatus conf_call_Scoreboard_objectives(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulListSink_ObjectiveInfo sink = {(uint32_t)sizeof sink, c, conf_push_ObjectiveInfo};
    const SoulListSink_ObjectiveInfo *out = &sink;
    return conf_done(c, t->objectives(c->plugin, out));
}

static SoulStatus conf_call_Scoreboard_objective_set(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulText a2;
    a2 = conf_text(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->objective_set(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Scoreboard_objective_set_format(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulText a3;
    a3 = conf_text(c);
    return conf_done(c, t->objective_set_format(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Scoreboard_scores(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulListSink_ScoreInfo sink = {(uint32_t)sizeof sink, c, conf_push_ScoreInfo};
    const SoulListSink_ScoreInfo *out = &sink;
    return conf_done(c, t->scores(c->plugin, a1, out));
}

static SoulStatus conf_call_Scoreboard_holders(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->holders(c->plugin, out));
}

static SoulStatus conf_call_Scoreboard_score_set_locked(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->score_set_locked(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Scoreboard_score_set_display(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulText a3;
    a3 = conf_text(c);
    return conf_done(c, t->score_set_display(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Scoreboard_score_set_format(ConfCall *c, const void *table) {
    const SoulScoreboard *t = (const SoulScoreboard *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulText a4;
    a4 = conf_text(c);
    return conf_done(c, t->score_set_format(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_BossBars_create(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->create(c->plugin, a1, a2));
}

static SoulStatus conf_call_BossBars_remove(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->remove(c->plugin, a1));
}

static SoulStatus conf_call_BossBars_get(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulBossBarState v; uint8_t canary[CONF_CANARY]; } o;
    SoulBossBarState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->get(c->plugin, a1, out));
}

static SoulStatus conf_call_BossBars_set(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulStr a1;
    a1 = conf_str(c);
    const SoulBossBarState *a2;
    { SoulBossBarState *p3 = (SoulBossBarState *)conf_alloc(c, sizeof *p3);
    conf_fill_BossBarState(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set(c->plugin, a1, a2));
}

static SoulStatus conf_call_BossBars_set_name(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_name(c->plugin, a1, a2));
}

static SoulStatus conf_call_BossBars_show(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->show(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_BossBars_list(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->list(c->plugin, out));
}

static SoulStatus conf_call_BossBars_info(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulListSink_BossBarInfo sink = {(uint32_t)sizeof sink, c, conf_push_BossBarInfo};
    const SoulListSink_BossBarInfo *out = &sink;
    return conf_done(c, t->info(c->plugin, a1, out));
}

static SoulStatus conf_call_BossBars_entity_bar(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_EntityBarInfo sink = {(uint32_t)sizeof sink, c, conf_push_EntityBarInfo};
    const SoulListSink_EntityBarInfo *out = &sink;
    return conf_done(c, t->entity_bar(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_BossBars_set_entity_bar(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulEntityBarState *a2;
    { SoulEntityBarState *p3 = (SoulEntityBarState *)conf_alloc(c, sizeof *p3);
    conf_fill_EntityBarState(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_entity_bar(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_BossBars_set_entity_bar_name(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_entity_bar_name(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_BossBars_show_entity_bar(ConfCall *c, const void *table) {
    const SoulBossBars *t = (const SoulBossBars *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->show_entity_bar(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Server_stats(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { SoulServerStats v; uint8_t canary[CONF_CANARY]; } o;
    SoulServerStats *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->stats(c->plugin, out));
}

static SoulStatus conf_call_Server_set_motd(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulText a1;
    a1 = conf_text(c);
    return conf_done(c, t->set_motd(c->plugin, a1));
}

static SoulStatus conf_call_Server_broadcast(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulText a1;
    a1 = conf_text(c);
    return conf_done(c, t->broadcast(c->plugin, a1));
}

static SoulStatus conf_call_Server_access_set(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    const SoulAccessEntry *a1;
    { SoulAccessEntry *p1 = (SoulAccessEntry *)conf_alloc(c, sizeof *p1);
    conf_fill_AccessEntry(c, &(*p1));
    a1 = p1; }
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->access_set(c->plugin, a1, a2));
}

static SoulStatus conf_call_Server_access_get(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulStr a3;
    a3 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->access_get(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Server_access_list(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->access_list(c->plugin, a1, out));
}

static SoulStatus conf_call_Server_tick_state(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->tick_state(c->plugin, out));
}

static SoulStatus conf_call_Server_set_pause_allowed(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulBool a1;
    a1 = conf_bool(c);
    return conf_done(c, t->set_pause_allowed(c->plugin, a1));
}

static SoulStatus conf_call_Server_save_players(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    return conf_done(c, t->save_players(c->plugin));
}

static SoulStatus conf_call_Server_whitelist_enforced(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->whitelist_enforced(c->plugin, out));
}

static SoulStatus conf_call_Server_set_whitelist_enforced(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulBool a1;
    a1 = conf_bool(c);
    return conf_done(c, t->set_whitelist_enforced(c->plugin, a1));
}

static SoulStatus conf_call_Server_spawn_protection(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_protection(c->plugin, out));
}

static SoulStatus conf_call_Server_set_spawn_protection(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_spawn_protection(c->plugin, a1));
}

static SoulStatus conf_call_Server_respawn_world(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { SoulWorldHandle v; uint8_t canary[CONF_CANARY]; } o;
    SoulWorldHandle *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->respawn_world(c->plugin, out));
}

static SoulStatus conf_call_Server_maintenance(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->maintenance(c->plugin, out));
}

static SoulStatus conf_call_Server_set_maintenance(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulBool a1;
    a1 = conf_bool(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->set_maintenance(c->plugin, a1, a2));
}

static SoulStatus conf_call_Server_schedule_restart(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->schedule_restart(c->plugin, a1, a2));
}

static SoulStatus conf_call_Server_cancel_restart(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->cancel_restart(c->plugin, out));
}

static SoulStatus conf_call_Server_start_backup(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    return conf_done(c, t->start_backup(c->plugin));
}

static SoulStatus conf_call_Server_start_pregen(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->start_pregen(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_Server_cancel_pregen(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->cancel_pregen(c->plugin, a1, out));
}

static SoulStatus conf_call_Server_tick_times(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulListSink_i64 sink = {(uint32_t)sizeof sink, c, conf_push_i64};
    const SoulListSink_i64 *out = &sink;
    return conf_done(c, t->tick_times(c->plugin, out));
}

static SoulStatus conf_call_Server_set_max_players(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_max_players(c->plugin, a1));
}

static SoulStatus conf_call_Server_set_pause_when_empty(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_pause_when_empty(c->plugin, a1));
}

static SoulStatus conf_call_Server_set_respawn_world(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    return conf_done(c, t->set_respawn_world(c->plugin, a1));
}

static SoulStatus conf_call_Server_update_resources(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    return conf_done(c, t->update_resources(c->plugin));
}

static SoulStatus conf_call_Server_next_entity_id(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->next_entity_id(c->plugin, out));
}

static SoulStatus conf_call_Server_frozen_ticks_to_run(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->frozen_ticks_to_run(c->plugin, out));
}

static SoulStatus conf_call_Server_ban_entries(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->ban_entries(c->plugin, a1, out));
}

static SoulStatus conf_call_Server_idle_timeout(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->idle_timeout(c->plugin, out));
}

static SoulStatus conf_call_Server_default_game_mode(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->default_game_mode(c->plugin, out));
}

static SoulStatus conf_call_Server_request_sprint(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->request_sprint(c->plugin, a1, out));
}

static SoulStatus conf_call_Server_save_players_now(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    return conf_done(c, t->save_players_now(conf_ctx(c)));
}

static SoulStatus conf_call_Server_tick_window(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    double a2;
    a2 = (double)conf_float(c);
    struct { SoulTickWindowStats v; uint8_t canary[CONF_CANARY]; } o;
    SoulTickWindowStats *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->tick_window(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Server_version(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulListSink_ServerVersion sink = {(uint32_t)sizeof sink, c, conf_push_ServerVersion};
    const SoulListSink_ServerVersion *out = &sink;
    return conf_done(c, t->version(c->plugin, out));
}

static SoulStatus conf_call_Server_motd(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->motd(c->plugin, out));
}

static SoulStatus conf_call_Server_resources(ConfCall *c, const void *table) {
    const SoulServer *t = (const SoulServer *)table;
    struct { SoulServerResources v; uint8_t canary[CONF_CANARY]; } o;
    SoulServerResources *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->resources(c->plugin, out));
}

static SoulStatus conf_call_Entities_location(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulLocation v; uint8_t canary[CONF_CANARY]; } o;
    SoulLocation *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->location(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_kind(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulKey v; uint8_t canary[CONF_CANARY]; } o;
    SoulKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->kind(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_teleport(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulLocation *a2;
    { SoulLocation *p3 = (SoulLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->teleport(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_set_velocity(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulVec3 a2;
    a2 = conf_vec3(c);
    return conf_done(c, t->set_velocity(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_spawn(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulSpawnSpec *a2;
    { SoulSpawnSpec *p3 = (SoulSpawnSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_SpawnSpec(c, &(*p3));
    a2 = p3; }
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Entities_remove(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->remove(conf_ctx(c), a1));
}

static SoulStatus conf_call_Entities_near(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulVec3 a2;
    a2 = conf_vec3(c);
    double a3;
    a3 = (double)conf_float(c);
    SoulKey a4;
    a4 = conf_key(c);
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->near(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Entities_in_box(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulAabb a2;
    conf_fill_Aabb(c, &a2);
    SoulKey a3;
    a3 = conf_key(c);
    SoulListSink_EntityInfo sink = {(uint32_t)sizeof sink, c, conf_push_EntityInfo};
    const SoulListSink_EntityInfo *out = &sink;
    return conf_done(c, t->in_box(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Entities_get(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulValue v; uint8_t canary[CONF_CANARY]; } o;
    SoulValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->get(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Entities_set(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const SoulValue *a3;
    { SoulValue *p5 = (SoulValue *)conf_alloc(c, sizeof *p5);
    conf_fill_Value(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Entities_name(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->name(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_set_name(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_name(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_passengers(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->passengers(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_vehicle(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->vehicle(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_mount(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    return conf_done(c, t->mount(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_dismount(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->dismount(conf_ctx(c), a1));
}

static SoulStatus conf_call_Entities_attribute(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    struct { SoulAttributeValue v; uint8_t canary[CONF_CANARY]; } o;
    SoulAttributeValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->attribute(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Entities_set_attribute_base(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->set_attribute_base(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Entities_modifiers(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    SoulListSink_AttributeModifier sink = {(uint32_t)sizeof sink, c, conf_push_AttributeModifier};
    const SoulListSink_AttributeModifier *out = &sink;
    return conf_done(c, t->modifiers(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Entities_add_modifier(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    const SoulAttributeModifier *a3;
    { SoulAttributeModifier *p5 = (SoulAttributeModifier *)conf_alloc(c, sizeof *p5);
    conf_fill_AttributeModifier(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->add_modifier(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Entities_remove_modifier(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->remove_modifier(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Entities_add_effect(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulEffectSpec *a2;
    { SoulEffectSpec *p3 = (SoulEffectSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_EffectSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->add_effect(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_remove_effect(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    return conf_done(c, t->remove_effect(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_nbt(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->nbt(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_merge_nbt(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->merge_nbt(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_data(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulListSink_DataValue sink = {(uint32_t)sizeof sink, c, conf_push_DataValue};
    const SoulListSink_DataValue *out = &sink;
    return conf_done(c, t->data(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Entities_set_data(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    const SoulDataValue *a3;
    { SoulDataValue *p5 = (SoulDataValue *)conf_alloc(c, sizeof *p5);
    conf_fill_DataValue(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set_data(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Entities_remove_data(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->remove_data(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_data_keys(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->data_keys(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_viewers(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->viewers(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_register_attribute(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->register_attribute(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Entities_act(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulActionSpec *a2;
    { SoulActionSpec *p3 = (SoulActionSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ActionSpec(c, &(*p3));
    a2 = p3; }
    struct { SoulValue v; uint8_t canary[CONF_CANARY]; } o;
    SoulValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->act(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Entities_damage(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    float a2;
    a2 = (float)conf_float(c);
    const SoulDamageSpec *a3;
    { SoulDamageSpec *p5 = (SoulDamageSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_DamageSpec(c, &(*p5));
    a3 = p5; }
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->damage(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Entities_act_text(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulActionSpec *a2;
    { SoulActionSpec *p3 = (SoulActionSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ActionSpec(c, &(*p3));
    a2 = p3; }
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->act_text(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Entities_touch_attribute(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    return conf_done(c, t->touch_attribute(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_velocity(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulVec3 v; uint8_t canary[CONF_CANARY]; } o;
    SoulVec3 *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->velocity(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_get_many(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItems_u32 a2;
    { uint32_t *e3 = (uint32_t *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = (uint32_t)conf_uint(c, sizeof(uint32_t));
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    SoulItemsMut_Value a3;
    { SoulValue *e7 = (SoulValue *)conf_alloc(c, 4 * sizeof *e7);
    a3.ptr = e7; a3.len = conf_count(c, 4); }
    return conf_done(c, t->get_many(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Entities_nbt_bytes(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->nbt_bytes(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Entities_merge_nbt_bytes(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->merge_nbt_bytes(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Entities_drop_slot(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItemStack a3;
    a3 = conf_stack(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const SoulSpawnSpec *a5;
    { SoulSpawnSpec *p9 = (SoulSpawnSpec *)conf_alloc(c, sizeof *p9);
    conf_fill_SpawnSpec(c, &(*p9));
    a5 = p9; }
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->drop_slot(conf_ctx(c), a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Entities_prepare_mob(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulKey a2;
    a2 = conf_key(c);
    SoulVec3 a3;
    a3 = conf_vec3(c);
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prepare_mob(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Entities_spawn_prepared(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const SoulSpawnSpec *a3;
    { SoulSpawnSpec *p5 = (SoulSpawnSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_SpawnSpec(c, &(*p5));
    a3 = p5; }
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_prepared(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Entities_discard_prepared(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->discard_prepared(c->plugin, a1));
}

static SoulStatus conf_call_Entities_prepared_property(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { double v; uint8_t canary[CONF_CANARY]; } o;
    double *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prepared_property(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Entities_set_prepared_property(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->set_prepared_property(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Entities_prepared_attribute(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulKey a2;
    a2 = conf_key(c);
    struct { SoulAttributeValue v; uint8_t canary[CONF_CANARY]; } o;
    SoulAttributeValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prepared_attribute(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Entities_set_prepared_base(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulKey a2;
    a2 = conf_key(c);
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->set_prepared_base(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Entities_prepared_slot(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->prepared_slot(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Entities_set_prepared_slot(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItemStack a3;
    a3 = conf_stack(c);
    return conf_done(c, t->set_prepared_slot(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Entities_prepared_data(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->prepared_data(c->plugin, a1, out));
}

static SoulStatus conf_call_Entities_in_box_into(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulAabb a2;
    conf_fill_Aabb(c, &a2);
    SoulKey a3;
    a3 = conf_key(c);
    SoulItemsMut_EntityInfo a4;
    { SoulEntityInfo *e7 = (SoulEntityInfo *)conf_alloc(c, 4 * sizeof *e7);
    a4.ptr = e7; a4.len = conf_count(c, 4); }
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->in_box_into(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Entities_all_into(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulKey a2;
    a2 = conf_key(c);
    SoulItemsMut_EntityInfo a3;
    { SoulEntityInfo *e5 = (SoulEntityInfo *)conf_alloc(c, 4 * sizeof *e5);
    a3.ptr = e5; a3.len = conf_count(c, 4); }
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->all_into(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Entities_watch_removal(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->watch_removal(c->plugin, a1, a2));
}

static SoulStatus conf_call_Entities_teleport_with(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulLocation *a2;
    { SoulLocation *p3 = (SoulLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->teleport_with(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Entities_move_now(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulLocation *a2;
    { SoulLocation *p3 = (SoulLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->move_now(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Entities_load_nbt_bytes(ConfCall *c, const void *table) {
    const SoulEntities *t = (const SoulEntities *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->load_nbt_bytes(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Ai_target(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->target(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Ai_set_target(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    return conf_done(c, t->set_target(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Ai_navigate(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulVec3 a2;
    a2 = conf_vec3(c);
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->navigate(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Ai_move_to(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulVec3 a2;
    a2 = conf_vec3(c);
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->move_to(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Ai_attack(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->attack(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Ai_add_goal(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulGoalSpec *a2;
    { SoulGoalSpec *p3 = (SoulGoalSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_GoalSpec(c, &(*p3));
    a2 = p3; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add_goal(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Ai_remove_goal(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->remove_goal(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Ai_clear_goals(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->clear_goals(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Ai_spawn_npc(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulNpcSpec *a2;
    { SoulNpcSpec *p3 = (SoulNpcSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_NpcSpec(c, &(*p3));
    a2 = p3; }
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_npc(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Ai_set_npc_profile(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->set_npc_profile(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Ai_add_context_goal(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulContextGoalSpec *a2;
    { SoulContextGoalSpec *p3 = (SoulContextGoalSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ContextGoalSpec(c, &(*p3));
    a2 = p3; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add_context_goal(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Ai_goals(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_GoalInfo sink = {(uint32_t)sizeof sink, c, conf_push_GoalInfo};
    const SoulListSink_GoalInfo *out = &sink;
    return conf_done(c, t->goals(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Ai_remove_vanilla_goals(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulKey a2;
    a2 = conf_key(c);
    return conf_done(c, t->remove_vanilla_goals(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Ai_find_path(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulVec3 a2;
    a2 = conf_vec3(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulListSink_PathPoint sink = {(uint32_t)sizeof sink, c, conf_push_PathPoint};
    const SoulListSink_PathPoint *out = &sink;
    return conf_done(c, t->find_path(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Ai_path(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_PathPoint sink = {(uint32_t)sizeof sink, c, conf_push_PathPoint};
    const SoulListSink_PathPoint *out = &sink;
    return conf_done(c, t->path(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Ai_nav_flags(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->nav_flags(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Ai_set_nav_flags(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_nav_flags(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Ai_look_at(ConfCall *c, const void *table) {
    const SoulAi *t = (const SoulAi *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulVec3 a2;
    a2 = conf_vec3(c);
    float a3;
    a3 = (float)conf_float(c);
    float a4;
    a4 = (float)conf_float(c);
    return conf_done(c, t->look_at(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_Worlds_list(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulListSink_WorldHandle sink = {(uint32_t)sizeof sink, c, conf_push_WorldHandle};
    const SoulListSink_WorldHandle *out = &sink;
    return conf_done(c, t->list(c->plugin, out));
}

static SoulStatus conf_call_Worlds_info(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulListSink_WorldInfo sink = {(uint32_t)sizeof sink, c, conf_push_WorldInfo};
    const SoulListSink_WorldInfo *out = &sink;
    return conf_done(c, t->info(c->plugin, a1, out));
}

static SoulStatus conf_call_Worlds_find(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulWorldHandle v; uint8_t canary[CONF_CANARY]; } o;
    SoulWorldHandle *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->find(c->plugin, a1, out));
}

static SoulStatus conf_call_Worlds_create(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    const SoulWorldCreate *a1;
    { SoulWorldCreate *p1 = (SoulWorldCreate *)conf_alloc(c, sizeof *p1);
    conf_fill_WorldCreate(c, &(*p1));
    a1 = p1; }
    struct { SoulWorldHandle v; uint8_t canary[CONF_CANARY]; } o;
    SoulWorldHandle *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->create(c->plugin, a1, out));
}

static SoulStatus conf_call_Worlds_open(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    const SoulWorldCreate *a1;
    { SoulWorldCreate *p1 = (SoulWorldCreate *)conf_alloc(c, sizeof *p1);
    conf_fill_WorldCreate(c, &(*p1));
    a1 = p1; }
    struct { SoulWorldHandle v; uint8_t canary[CONF_CANARY]; } o;
    SoulWorldHandle *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Worlds_unload(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->unload(c->plugin, a1, a2));
}

static SoulStatus conf_call_Worlds_time(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { int64_t v; uint8_t canary[CONF_CANARY]; } o;
    int64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->time(c->plugin, a1, out));
}

static SoulStatus conf_call_Worlds_set_time(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int64_t a2;
    a2 = (int64_t)conf_int(c, sizeof(int64_t));
    return conf_done(c, t->set_time(c->plugin, a1, a2));
}

static SoulStatus conf_call_Worlds_weather(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { SoulWeatherInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulWeatherInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->weather(c->plugin, a1, out));
}

static SoulStatus conf_call_Worlds_set_weather(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_weather(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Worlds_game_rule(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->game_rule(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Worlds_set_game_rule(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->set_game_rule(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Worlds_spawn(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { SoulLocation v; uint8_t canary[CONF_CANARY]; } o;
    SoulLocation *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Worlds_set_spawn(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulLocation *a2;
    { SoulLocation *p3 = (SoulLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_spawn(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Worlds_border(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { SoulBorderInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulBorderInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->border(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Worlds_set_border(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulBorderInfo *a2;
    { SoulBorderInfo *p3 = (SoulBorderInfo *)conf_alloc(c, sizeof *p3);
    conf_fill_BorderInfo(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_border(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Worlds_explode(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulExplosionSpec *a2;
    { SoulExplosionSpec *p3 = (SoulExplosionSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ExplosionSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->explode(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Worlds_raytrace(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulRaySpec *a2;
    { SoulRaySpec *p3 = (SoulRaySpec *)conf_alloc(c, sizeof *p3);
    conf_fill_RaySpec(c, &(*p3));
    a2 = p3; }
    struct { SoulRayHit v; uint8_t canary[CONF_CANARY]; } o;
    SoulRayHit *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->raytrace(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Worlds_collision_boxes(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulAabb a2;
    conf_fill_Aabb(c, &a2);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulListSink_Aabb sink = {(uint32_t)sizeof sink, c, conf_push_Aabb};
    const SoulListSink_Aabb *out = &sink;
    return conf_done(c, t->collision_boxes(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Worlds_box_check(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulAabb a2;
    conf_fill_Aabb(c, &a2);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->box_check(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Worlds_collide_move(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulMoveQuery *a2;
    { SoulMoveQuery *p3 = (SoulMoveQuery *)conf_alloc(c, sizeof *p3);
    conf_fill_MoveQuery(c, &(*p3));
    a2 = p3; }
    struct { SoulMoveResult v; uint8_t canary[CONF_CANARY]; } o;
    SoulMoveResult *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->collide_move(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Worlds_strike_lightning(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulVec3 a2;
    a2 = conf_vec3(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulUuid v; uint8_t canary[CONF_CANARY]; } o;
    SoulUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->strike_lightning(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Worlds_game_time(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { int64_t v; uint8_t canary[CONF_CANARY]; } o;
    int64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->game_time(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Worlds_sky_darken(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->sky_darken(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Worlds_view_distance(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->view_distance(c->plugin, a1, out));
}

static SoulStatus conf_call_Worlds_set_view_distance(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_view_distance(c->plugin, a1, a2));
}

static SoulStatus conf_call_Worlds_simulation_distance(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->simulation_distance(c->plugin, a1, out));
}

static SoulStatus conf_call_Worlds_set_simulation_distance(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_simulation_distance(c->plugin, a1, a2));
}

static SoulStatus conf_call_Worlds_place_feature(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulFeatureSpec *a2;
    { SoulFeatureSpec *p3 = (SoulFeatureSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_FeatureSpec(c, &(*p3));
    a2 = p3; }
    SoulListSink_FeatureBlock sink = {(uint32_t)sizeof sink, c, conf_push_FeatureBlock};
    const SoulListSink_FeatureBlock *out = &sink;
    return conf_done(c, t->place_feature(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Worlds_spawn_limit(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_limit(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Worlds_set_spawn_limit(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_spawn_limit(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Worlds_ticks_per_spawn(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->ticks_per_spawn(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Worlds_set_ticks_per_spawn(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_ticks_per_spawn(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Worlds_spawn_flags(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_flags(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Worlds_set_spawn_flags(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_spawn_flags(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Worlds_bonus_chest(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->bonus_chest(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Worlds_game_event(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulKey a2;
    a2 = conf_key(c);
    SoulVec3 a3;
    a3 = conf_vec3(c);
    SoulUuid a4;
    a4 = conf_uuid(c);
    return conf_done(c, t->game_event(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_Worlds_locate_structure(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulStr a3;
    a3 = conf_str(c);
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBool a5;
    a5 = conf_bool(c);
    struct { SoulStructureHit v; uint8_t canary[CONF_CANARY]; } o;
    SoulStructureHit *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->locate_structure(conf_ctx(c), a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Worlds_dragon_fight(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { SoulDragonFightInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulDragonFightInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->dragon_fight(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Worlds_dragon_fight_act(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int64_t a3;
    a3 = (int64_t)conf_int(c, sizeof(int64_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->dragon_fight_act(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Worlds_locate_biome(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulBiomeSearch *a2;
    { SoulBiomeSearch *p3 = (SoulBiomeSearch *)conf_alloc(c, sizeof *p3);
    conf_fill_BiomeSearch(c, &(*p3));
    a2 = p3; }
    struct { SoulBiomeHit v; uint8_t canary[CONF_CANARY]; } o;
    SoulBiomeHit *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->locate_biome(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Worlds_prop(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulValue v; uint8_t canary[CONF_CANARY]; } o;
    SoulValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prop(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Worlds_set_prop(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const SoulValue *a3;
    { SoulValue *p5 = (SoulValue *)conf_alloc(c, sizeof *p5);
    conf_fill_Value(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set_prop(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Worlds_lightning_target(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulBool a3;
    a3 = conf_bool(c);
    struct { SoulValue v; uint8_t canary[CONF_CANARY]; } o;
    SoulValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->lightning_target(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Worlds_plugin_data(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->plugin_data(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Worlds_set_plugin_data(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBytes a5;
    a5 = conf_bytes(c);
    return conf_done(c, t->set_plugin_data(conf_ctx(c), a1, a2, a3, a4, a5));
}

static SoulStatus conf_call_Worlds_respawn_position(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulLocation *a2;
    { SoulLocation *p3 = (SoulLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    SoulBool a3;
    a3 = conf_bool(c);
    struct { SoulLocation v; uint8_t canary[CONF_CANARY]; } o;
    SoulLocation *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->respawn_position(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Worlds_poi(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulListSink_PoiHit sink = {(uint32_t)sizeof sink, c, conf_push_PoiHit};
    const SoulListSink_PoiHit *out = &sink;
    return conf_done(c, t->poi(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Worlds_clock(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulKey a2;
    a2 = conf_key(c);
    struct { SoulClockInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulClockInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->clock(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Worlds_set_clock(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulKey a2;
    a2 = conf_key(c);
    const SoulClockInfo *a3;
    { SoulClockInfo *p5 = (SoulClockInfo *)conf_alloc(c, sizeof *p5);
    conf_fill_ClockInfo(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set_clock(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Worlds_structure_at(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulStr a3;
    a3 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->structure_at(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Worlds_particles(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulParticleSpec *a2;
    { SoulParticleSpec *p3 = (SoulParticleSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ParticleSpec(c, &(*p3));
    a2 = p3; }
    const SoulBroadcast *a3;
    { SoulBroadcast *p7 = (SoulBroadcast *)conf_alloc(c, sizeof *p7);
    conf_fill_Broadcast(c, &(*p7));
    a3 = p7; }
    return conf_done(c, t->particles(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Worlds_play_sound(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulSoundSpec *a2;
    { SoulSoundSpec *p3 = (SoulSoundSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_SoundSpec(c, &(*p3));
    a2 = p3; }
    const SoulBroadcast *a3;
    { SoulBroadcast *p7 = (SoulBroadcast *)conf_alloc(c, sizeof *p7);
    conf_fill_Broadcast(c, &(*p7));
    a3 = p7; }
    return conf_done(c, t->play_sound(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Worlds_plan_feature(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    const SoulFeatureSpec *a1;
    { SoulFeatureSpec *p1 = (SoulFeatureSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_FeatureSpec(c, &(*p1));
    a1 = p1; }
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulItems_u32 a3;
    { uint32_t *e7 = (uint32_t *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = (uint32_t)conf_uint(c, sizeof(uint32_t));
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    SoulListSink_FeatureBlock sink = {(uint32_t)sizeof sink, c, conf_push_FeatureBlock};
    const SoulListSink_FeatureBlock *out = &sink;
    return conf_done(c, t->plan_feature(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Worlds_save_now(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->save_now(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Worlds_unload_now(ConfCall *c, const void *table) {
    const SoulWorlds *t = (const SoulWorlds *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->unload_now(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Blocks_parse_state(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulBlockState v; uint8_t canary[CONF_CANARY]; } o;
    SoulBlockState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->parse_state(c->plugin, a1, out));
}

static SoulStatus conf_call_Blocks_state_text(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulBlockState a1;
    a1 = conf_state(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->state_text(c->plugin, a1, out));
}

static SoulStatus conf_call_Blocks_state_type(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulBlockState a1;
    a1 = conf_state(c);
    struct { SoulKey v; uint8_t canary[CONF_CANARY]; } o;
    SoulKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->state_type(c->plugin, a1, out));
}

static SoulStatus conf_call_Blocks_get(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    struct { SoulBlockState v; uint8_t canary[CONF_CANARY]; } o;
    SoulBlockState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->get(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_set(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulBlockState a3;
    a3 = conf_state(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->set(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Blocks_get_box(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockBox a2;
    conf_fill_BlockBox(c, &a2);
    SoulItemsMut_BlockState a3;
    { SoulBlockState *e5 = (SoulBlockState *)conf_alloc(c, 4 * sizeof *e5);
    a3.ptr = e5; a3.len = conf_count(c, 4); }
    return conf_done(c, t->get_box(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Blocks_set_box(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockBox a2;
    conf_fill_BlockBox(c, &a2);
    SoulItems_BlockState a3;
    { SoulBlockState *e5 = (SoulBlockState *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_state(c);
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->set_box(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Blocks_entity_nbt(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->entity_nbt(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_merge_entity_nbt(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->merge_entity_nbt(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Blocks_biome(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    struct { SoulKey v; uint8_t canary[CONF_CANARY]; } o;
    SoulKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->biome(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_set_biome(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockBox a2;
    conf_fill_BlockBox(c, &a2);
    SoulKey a3;
    a3 = conf_key(c);
    return conf_done(c, t->set_biome(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Blocks_light(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    struct { SoulLight v; uint8_t canary[CONF_CANARY]; } o;
    SoulLight *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->light(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_destroy(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulItemStack a3;
    a3 = conf_stack(c);
    SoulUuid a4;
    a4 = conf_uuid(c);
    uint32_t a5;
    a5 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->destroy(conf_ctx(c), a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Blocks_drops(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulItemStack a3;
    a3 = conf_stack(c);
    SoulUuid a4;
    a4 = conf_uuid(c);
    SoulListSink_ItemStack sink = {(uint32_t)sizeof sink, c, conf_push_ItemStack};
    const SoulListSink_ItemStack *out = &sink;
    return conf_done(c, t->drops(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Blocks_signal(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->signal(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Blocks_bone_meal(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->bone_meal(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_tick_block(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->tick_block(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Blocks_can_survive(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulBlockState a3;
    a3 = conf_state(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->can_survive(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_ring_bell(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulUuid a3;
    a3 = conf_uuid(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->ring_bell(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Blocks_bell(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    struct { SoulBellState v; uint8_t canary[CONF_CANARY]; } o;
    SoulBellState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->bell(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_release_bees(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->release_bees(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_add_bee(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulUuid a3;
    a3 = conf_uuid(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add_bee(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_face_sturdy(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulBlockState a1;
    a1 = conf_state(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->face_sturdy(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_state_shape(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulBlockState a1;
    a1 = conf_state(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulListSink_Aabb sink = {(uint32_t)sizeof sink, c, conf_push_Aabb};
    const SoulListSink_Aabb *out = &sink;
    return conf_done(c, t->state_shape(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Blocks_dispense(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->dispense(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_stop_jukebox(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->stop_jukebox(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_destroy_progress(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulUuid a3;
    a3 = conf_uuid(c);
    struct { float v; uint8_t canary[CONF_CANARY]; } o;
    float *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->destroy_progress(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_is_suffocating(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->is_suffocating(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_prop(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulValue v; uint8_t canary[CONF_CANARY]; } o;
    SoulValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prop(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_set_prop(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const SoulValue *a4;
    { SoulValue *p7 = (SoulValue *)conf_alloc(c, sizeof *p7);
    conf_fill_Value(c, &(*p7));
    a4 = p7; }
    return conf_done(c, t->set_prop(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_Blocks_act(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    const SoulBlockActionSpec *a3;
    { SoulBlockActionSpec *p5 = (SoulBlockActionSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_BlockActionSpec(c, &(*p5));
    a3 = p5; }
    struct { SoulValue v; uint8_t canary[CONF_CANARY]; } o;
    SoulValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->act(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_read_key(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { SoulReadKey v; uint8_t canary[CONF_CANARY]; } o;
    SoulReadKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->read_key(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Blocks_heights(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItemsMut_i32 a5;
    { int32_t *e9 = (int32_t *)conf_alloc(c, 4 * sizeof *e9);
    a5.ptr = e9; a5.len = conf_count(c, 4); }
    return conf_done(c, t->heights(conf_ctx(c), a1, a2, a3, a4, a5));
}

static SoulStatus conf_call_Blocks_data(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulStr a3;
    a3 = conf_str(c);
    SoulListSink_DataValue sink = {(uint32_t)sizeof sink, c, conf_push_DataValue};
    const SoulListSink_DataValue *out = &sink;
    return conf_done(c, t->data(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_set_data(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulStr a3;
    a3 = conf_str(c);
    const SoulDataValue *a4;
    { SoulDataValue *p7 = (SoulDataValue *)conf_alloc(c, sizeof *p7);
    conf_fill_DataValue(c, &(*p7));
    a4 = p7; }
    return conf_done(c, t->set_data(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_Blocks_remove_data(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->remove_data(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Blocks_data_keys(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->data_keys(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_entity_nbt_bytes(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->entity_nbt_bytes(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Blocks_merge_entity_nbt_bytes(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->merge_entity_nbt_bytes(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Blocks_update_state(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    const SoulBlockUpdate *a3;
    { SoulBlockUpdate *p5 = (SoulBlockUpdate *)conf_alloc(c, sizeof *p5);
    conf_fill_BlockUpdate(c, &(*p5));
    a3 = p5; }
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->update_state(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Blocks_state_outline(ConfCall *c, const void *table) {
    const SoulBlocks *t = (const SoulBlocks *)table;
    SoulBlockState a1;
    a1 = conf_state(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulListSink_Aabb sink = {(uint32_t)sizeof sink, c, conf_push_Aabb};
    const SoulListSink_Aabb *out = &sink;
    return conf_done(c, t->state_outline(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Chunks_state(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->state(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Chunks_load(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->load(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Chunks_set_force_loaded(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBool a4;
    a4 = conf_bool(c);
    return conf_done(c, t->set_force_loaded(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_Chunks_set_ticket(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBool a4;
    a4 = conf_bool(c);
    return conf_done(c, t->set_ticket(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_Chunks_capture(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->capture(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Chunks_capture_nbt(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->capture_nbt(c->plugin, a1, out));
}

static SoulStatus conf_call_Chunks_read(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulChunkData *a2;
    { SoulChunkData *p3 = (SoulChunkData *)conf_alloc(c, sizeof *p3);
    conf_fill_ChunkData(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->read(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Chunks_write(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulChunkData *a2;
    { SoulChunkData *p3 = (SoulChunkData *)conf_alloc(c, sizeof *p3);
    conf_fill_ChunkData(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->write(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Chunks_read_queued(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulChunkData *a2;
    { SoulChunkData *p3 = (SoulChunkData *)conf_alloc(c, sizeof *p3);
    conf_fill_ChunkData(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->read_queued(c->plugin, a1, a2));
}

static SoulStatus conf_call_Chunks_write_queued(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulChunkData *a2;
    { SoulChunkData *p3 = (SoulChunkData *)conf_alloc(c, sizeof *p3);
    conf_fill_ChunkData(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->write_queued(c->plugin, a1, a2));
}

static SoulStatus conf_call_Chunks_request(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const SoulChunkRequestSpec *a5;
    { SoulChunkRequestSpec *p9 = (SoulChunkRequestSpec *)conf_alloc(c, sizeof *p9);
    conf_fill_ChunkRequestSpec(c, &(*p9));
    a5 = p9; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->request(c->plugin, a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Chunks_unload(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBool a4;
    a4 = conf_bool(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->unload(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Chunks_is_force_loaded(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->is_force_loaded(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Chunks_force_loaded(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulListSink_i64 sink = {(uint32_t)sizeof sink, c, conf_push_i64};
    const SoulListSink_i64 *out = &sink;
    return conf_done(c, t->force_loaded(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Chunks_refresh(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->refresh(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Chunks_structures(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulListSink_StructureRef sink = {(uint32_t)sizeof sink, c, conf_push_StructureRef};
    const SoulListSink_StructureRef *out = &sink;
    return conf_done(c, t->structures(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Chunks_set_inhabited_time(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int64_t a4;
    a4 = (int64_t)conf_int(c, sizeof(int64_t));
    return conf_done(c, t->set_inhabited_time(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_Chunks_light(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->light(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Chunks_loaded(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulListSink_i64 sink = {(uint32_t)sizeof sink, c, conf_push_i64};
    const SoulListSink_i64 *out = &sink;
    return conf_done(c, t->loaded(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Chunks_capture_queued(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulItems_i64 a2;
    { int64_t *e3 = (int64_t *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = (int64_t)conf_int(c, sizeof(int64_t));
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    SoulItemsMut_u64 a3;
    { uint64_t *e7 = (uint64_t *)conf_alloc(c, 4 * sizeof *e7);
    a3.ptr = e7; a3.len = conf_count(c, 4); }
    return conf_done(c, t->capture_queued(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Chunks_release_capture(ConfCall *c, const void *table) {
    const SoulChunks *t = (const SoulChunks *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release_capture(c->plugin, a1));
}

static SoulStatus conf_call_Items_create(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulKey a1;
    a1 = conf_key(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->create(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Items_from_snbt(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->from_snbt(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_to_snbt(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->to_snbt(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_from_nbt(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulBytes a1;
    a1 = conf_bytes(c);
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->from_nbt(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_to_nbt(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->to_nbt(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_copy(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->copy(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_release(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    return conf_done(c, t->release(c->plugin, a1));
}

static SoulStatus conf_call_Items_kind(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    struct { SoulKey v; uint8_t canary[CONF_CANARY]; } o;
    SoulKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->kind(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_count(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->count(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_set_count(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_count(c->plugin, a1, a2));
}

static SoulStatus conf_call_Items_same(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulItemStack a2;
    a2 = conf_stack(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->same(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Items_component(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->component(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Items_set_component(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->set_component(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Items_data(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulListSink_DataValue sink = {(uint32_t)sizeof sink, c, conf_push_DataValue};
    const SoulListSink_DataValue *out = &sink;
    return conf_done(c, t->data(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Items_set_data(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulStr a2;
    a2 = conf_str(c);
    const SoulDataValue *a3;
    { SoulDataValue *p5 = (SoulDataValue *)conf_alloc(c, sizeof *p5);
    conf_fill_DataValue(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set_data(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Items_remove_data(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->remove_data(c->plugin, a1, a2));
}

static SoulStatus conf_call_Items_data_keys(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->data_keys(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_enchant_with_levels(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBool a3;
    a3 = conf_bool(c);
    int64_t a4;
    a4 = (int64_t)conf_int(c, sizeof(int64_t));
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->enchant_with_levels(c->plugin, a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Items_damage_item(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBool a3;
    a3 = conf_bool(c);
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->damage_item(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Items_fuel_ticks(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->fuel_ticks(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_components(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->components(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_set_components(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->set_components(c->plugin, a1, a2));
}

static SoulStatus conf_call_Items_reset_component(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->reset_component(c->plugin, a1, a2));
}

static SoulStatus conf_call_Items_wire_len(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulBytes a1;
    a1 = conf_bytes(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->wire_len(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_from_wire(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulBytes a1;
    a1 = conf_bytes(c);
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->from_wire(c->plugin, a1, out));
}

static SoulStatus conf_call_Items_to_wire(ConfCall *c, const void *table) {
    const SoulItems *t = (const SoulItems *)table;
    SoulItemStack a1;
    a1 = conf_stack(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->to_wire(c->plugin, a1, out));
}

static SoulStatus conf_call_Inventories_slot(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->slot(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Inventories_set_slot(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulItemStack a3;
    a3 = conf_stack(c);
    return conf_done(c, t->set_slot(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Inventories_give(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItemStack a2;
    a2 = conf_stack(c);
    return conf_done(c, t->give(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Inventories_open_menu(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulMenuSpec *a2;
    { SoulMenuSpec *p3 = (SoulMenuSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_MenuSpec(c, &(*p3));
    a2 = p3; }
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open_menu(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Inventories_menu_slot(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->menu_slot(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Inventories_set_menu_slot(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItemStack a3;
    a3 = conf_stack(c);
    return conf_done(c, t->set_menu_slot(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Inventories_close_menu(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->close_menu(conf_ctx(c), a1));
}

static SoulStatus conf_call_Inventories_create_container(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->create_container(c->plugin, a1, out));
}

static SoulStatus conf_call_Inventories_release_container(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release_container(c->plugin, a1));
}

static SoulStatus conf_call_Inventories_container_slot(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->container_slot(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Inventories_set_container_slot(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItemStack a3;
    a3 = conf_stack(c);
    return conf_done(c, t->set_container_slot(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Inventories_container_version(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->container_version(c->plugin, a1, out));
}

static SoulStatus conf_call_Inventories_set_menu_title(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_menu_title(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Inventories_menu_cursor(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulItemStack v; uint8_t canary[CONF_CANARY]; } o;
    SoulItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->menu_cursor(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_set_menu_cursor(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItemStack a2;
    a2 = conf_stack(c);
    return conf_done(c, t->set_menu_cursor(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Inventories_menu_data(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->menu_data(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Inventories_set_menu_data(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_menu_data(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Inventories_anvil_text(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->anvil_text(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_anvil(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulAnvilState v; uint8_t canary[CONF_CANARY]; } o;
    SoulAnvilState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->anvil(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_set_anvil(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulAnvilState *a2;
    { SoulAnvilState *p3 = (SoulAnvilState *)conf_alloc(c, sizeof *p3);
    conf_fill_AnvilState(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_anvil(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Inventories_menu_recipe(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulKey v; uint8_t canary[CONF_CANARY]; } o;
    SoulKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->menu_recipe(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_merchant(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulMerchantMenuInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulMerchantMenuInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->merchant(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_menu_offers(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->menu_offers(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_broadcast_changes(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->broadcast_changes(conf_ctx(c), a1));
}

static SoulStatus conf_call_Inventories_move_slot(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->move_slot(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Inventories_swap_slots(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->swap_slots(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Inventories_take_into(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    uint64_t a3;
    a3 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a5;
    a5 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->take_into(conf_ctx(c), a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Inventories_holder_size(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->holder_size(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_slots(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItemsMut_ItemStack a3;
    { SoulItemStack *e7 = (SoulItemStack *)conf_alloc(c, 4 * sizeof *e7);
    a3.ptr = e7; a3.len = conf_count(c, 4); }
    return conf_done(c, t->slots(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Inventories_set_slots(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItems_ItemStack a3;
    { SoulItemStack *e7 = (SoulItemStack *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = conf_stack(c);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->set_slots(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Inventories_offers(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    SoulListSink_MerchantOffer sink = {(uint32_t)sizeof sink, c, conf_push_MerchantOffer};
    const SoulListSink_MerchantOffer *out = &sink;
    return conf_done(c, t->offers(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_set_offers(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    SoulItems_MerchantOffer a2;
    { SoulMerchantOffer *e5 = (SoulMerchantOffer *)conf_alloc(c, 1 * sizeof *e5);
    conf_fill_MerchantOffer(c, &e5[0]);
    a2.ptr = e5; a2.len = conf_count(c, 1); }
    return conf_done(c, t->set_offers(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Inventories_holder_max_stack(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->holder_max_stack(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Inventories_set_holder_max_stack(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_holder_max_stack(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_Inventories_slot_contents(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItemsMut_SlotContent a3;
    { SoulSlotContent *e7 = (SoulSlotContent *)conf_alloc(c, 4 * sizeof *e7);
    a3.ptr = e7; a3.len = conf_count(c, 4); }
    return conf_done(c, t->slot_contents(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Inventories_set_slot_contents(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    const SoulHolder *a1;
    { SoulHolder *p1 = (SoulHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItems_SlotContent a3;
    { SoulSlotContent *e7 = (SoulSlotContent *)conf_alloc(c, 1 * sizeof *e7);
    conf_fill_SlotContent(c, &e7[0]);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->set_slot_contents(conf_ctx(c), a1, a2, a3));
}

static SoulStatus conf_call_Inventories_player_stamps(ConfCall *c, const void *table) {
    const SoulInventories *t = (const SoulInventories *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItemsMut_u64 a2;
    { uint64_t *e3 = (uint64_t *)conf_alloc(c, 4 * sizeof *e3);
    a2.ptr = e3; a2.len = conf_count(c, 4); }
    return conf_done(c, t->player_stamps(conf_ctx(c), a1, a2));
}

static SoulStatus conf_call_MenuTargets_identity(ConfCall *c, const void *table) {
    const SoulMenuTargets *t = (const SoulMenuTargets *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->identity(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_MenuTargets_open_target(ConfCall *c, const void *table) {
    const SoulMenuTargets *t = (const SoulMenuTargets *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulMenuTarget *a2;
    { SoulMenuTarget *p3 = (SoulMenuTarget *)conf_alloc(c, sizeof *p3);
    conf_fill_MenuTarget(c, &(*p3));
    a2 = p3; }
    SoulStr a3;
    a3 = conf_str(c);
    SoulText a4;
    a4 = conf_text(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open_target(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_MenuTargets_close_target(ConfCall *c, const void *table) {
    const SoulMenuTargets *t = (const SoulMenuTargets *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->close_target(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_MenuTargets_open_remote(ConfCall *c, const void *table) {
    const SoulMenuTargets *t = (const SoulMenuTargets *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulMenuTarget *a2;
    { SoulMenuTarget *p3 = (SoulMenuTarget *)conf_alloc(c, sizeof *p3);
    conf_fill_MenuTarget(c, &(*p3));
    a2 = p3; }
    SoulStr a3;
    a3 = conf_str(c);
    SoulText a4;
    a4 = conf_text(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open_remote(conf_ctx(c), a1, a2, a3, a4, out));
}

static SoulStatus conf_call_MenuTargets_close_remote(ConfCall *c, const void *table) {
    const SoulMenuTargets *t = (const SoulMenuTargets *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->close_remote(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_MenuTargets_prepare_target(ConfCall *c, const void *table) {
    const SoulMenuTargets *t = (const SoulMenuTargets *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulMenuTarget *a2;
    { SoulMenuTarget *p3 = (SoulMenuTarget *)conf_alloc(c, sizeof *p3);
    conf_fill_MenuTarget(c, &(*p3));
    a2 = p3; }
    SoulStr a3;
    a3 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prepare_target(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_MenuTargets_unlocks(ConfCall *c, const void *table) {
    const SoulMenuTargets *t = (const SoulMenuTargets *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulItemStack a3;
    a3 = conf_stack(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->unlocks(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_MenuStorage_track(ConfCall *c, const void *table) {
    const SoulMenuStorage *t = (const SoulMenuStorage *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->track(c->plugin, a1));
}

static SoulStatus conf_call_MenuStorage_deposits(ConfCall *c, const void *table) {
    const SoulMenuStorage *t = (const SoulMenuStorage *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->deposits(c->plugin, a1, out));
}

static SoulStatus conf_call_MenuStorage_attach(ConfCall *c, const void *table) {
    const SoulMenuStorage *t = (const SoulMenuStorage *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint64_t a3;
    a3 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint64_t a4;
    a4 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->attach(conf_ctx(c), a1, a2, a3, a4));
}

static SoulStatus conf_call_MenuStorage_restore(ConfCall *c, const void *table) {
    const SoulMenuStorage *t = (const SoulMenuStorage *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItemStack a2;
    a2 = conf_stack(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->restore(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_MenuStorage_restore_saved(ConfCall *c, const void *table) {
    const SoulMenuStorage *t = (const SoulMenuStorage *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItemStack a2;
    a2 = conf_stack(c);
    SoulUuid a3;
    a3 = conf_uuid(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->restore_saved(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Recipes_list(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->list(c->plugin, out));
}

static SoulStatus conf_call_Recipes_info(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulListSink_Recipe sink = {(uint32_t)sizeof sink, c, conf_push_Recipe};
    const SoulListSink_Recipe *out = &sink;
    return conf_done(c, t->info(c->plugin, a1, out));
}

static SoulStatus conf_call_Recipes_add(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    const SoulRecipe *a1;
    { SoulRecipe *p1 = (SoulRecipe *)conf_alloc(c, sizeof *p1);
    conf_fill_Recipe(c, &(*p1));
    a1 = p1; }
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add(c->plugin, a1, out));
}

static SoulStatus conf_call_Recipes_remove(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->remove(c->plugin, a1, out));
}

static SoulStatus conf_call_Recipes_discover(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulBool a3;
    a3 = conf_bool(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->discover(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Recipes_discovered(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->discovered(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Recipes_clear(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    return conf_done(c, t->clear(c->plugin));
}

static SoulStatus conf_call_Recipes_craft(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulItems_ItemStack a2;
    { SoulItemStack *e3 = (SoulItemStack *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_stack(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    SoulListSink_ItemStack sink = {(uint32_t)sizeof sink, c, conf_push_ItemStack};
    const SoulListSink_ItemStack *out = &sink;
    return conf_done(c, t->craft(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Recipes_craft_recipe(ConfCall *c, const void *table) {
    const SoulRecipes *t = (const SoulRecipes *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulItems_ItemStack a2;
    { SoulItemStack *e3 = (SoulItemStack *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_stack(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->craft_recipe(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Advancements_list(ConfCall *c, const void *table) {
    const SoulAdvancements *t = (const SoulAdvancements *)table;
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->list(c->plugin, out));
}

static SoulStatus conf_call_Advancements_info(ConfCall *c, const void *table) {
    const SoulAdvancements *t = (const SoulAdvancements *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulListSink_AdvancementInfo sink = {(uint32_t)sizeof sink, c, conf_push_AdvancementInfo};
    const SoulListSink_AdvancementInfo *out = &sink;
    return conf_done(c, t->info(c->plugin, a1, out));
}

static SoulStatus conf_call_Advancements_progress(ConfCall *c, const void *table) {
    const SoulAdvancements *t = (const SoulAdvancements *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulListSink_CriterionProgress sink = {(uint32_t)sizeof sink, c, conf_push_CriterionProgress};
    const SoulListSink_CriterionProgress *out = &sink;
    return conf_done(c, t->progress(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Advancements_load(ConfCall *c, const void *table) {
    const SoulAdvancements *t = (const SoulAdvancements *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->load(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Advancements_remove(ConfCall *c, const void *table) {
    const SoulAdvancements *t = (const SoulAdvancements *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->remove(c->plugin, a1, out));
}

static SoulStatus conf_call_Advancements_toast(ConfCall *c, const void *table) {
    const SoulAdvancements *t = (const SoulAdvancements *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulToastSpec *a2;
    { SoulToastSpec *p3 = (SoulToastSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ToastSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->toast(c->plugin, a1, a2));
}

static SoulStatus conf_call_Scheduler_schedule(ConfCall *c, const void *table) {
    const SoulScheduler *t = (const SoulScheduler *)table;
    const SoulTaskSpec *a1;
    { SoulTaskSpec *p1 = (SoulTaskSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_TaskSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->schedule(c->plugin, a1, out));
}

static SoulStatus conf_call_Scheduler_cancel(ConfCall *c, const void *table) {
    const SoulScheduler *t = (const SoulScheduler *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->cancel(c->plugin, a1));
}

static SoulStatus conf_call_Scheduler_current(ConfCall *c, const void *table) {
    const SoulScheduler *t = (const SoulScheduler *)table;
    struct { SoulOwner v; uint8_t canary[CONF_CANARY]; } o;
    SoulOwner *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->current(conf_ctx(c), out));
}

static SoulStatus conf_call_Scheduler_of_entity(ConfCall *c, const void *table) {
    const SoulScheduler *t = (const SoulScheduler *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulOwner v; uint8_t canary[CONF_CANARY]; } o;
    SoulOwner *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->of_entity(c->plugin, a1, out));
}

static SoulStatus conf_call_Scheduler_thread_ctx(ConfCall *c, const void *table) {
    const SoulScheduler *t = (const SoulScheduler *)table;
    struct { SoulContext *v; uint8_t canary[CONF_CANARY]; } o;
    SoulContext * *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->thread_ctx(c->plugin, out));
}

static SoulStatus conf_call_Network_subscribe(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    const SoulPacketSpec *a1;
    { SoulPacketSpec *p1 = (SoulPacketSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_PacketSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->subscribe(c->plugin, a1, out));
}

static SoulStatus conf_call_Network_unsubscribe(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->unsubscribe(c->plugin, a1));
}

static SoulStatus conf_call_Network_packet_id(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStr a3;
    a3 = conf_str(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->packet_id(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Network_packet_name(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->packet_name(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Network_protocol_version(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->protocol_version(c->plugin, out));
}

static SoulStatus conf_call_Network_send(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->send(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Network_receive(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->receive(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Network_register_channel(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->register_channel(c->plugin, a1));
}

static SoulStatus conf_call_Network_send_plugin_message(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->send_plugin_message(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Network_subscribe_transactions(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    const SoulTransactionSpec *a1;
    { SoulTransactionSpec *p1 = (SoulTransactionSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_TransactionSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->subscribe_transactions(c->plugin, a1, out));
}

static SoulStatus conf_call_Network_unsubscribe_transactions(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->unsubscribe_transactions(c->plugin, a1));
}

static SoulStatus conf_call_Network_send_transaction(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->send_transaction(c->plugin, a1, out));
}

static SoulStatus conf_call_Network_send_connection(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulBytes a2;
    a2 = conf_bytes(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->send_connection(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Network_receive_connection(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulBytes a2;
    a2 = conf_bytes(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->receive_connection(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Network_hold_configuration(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->hold_configuration(c->plugin, a1));
}

static SoulStatus conf_call_Network_release_configuration(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release_configuration(c->plugin, a1));
}

static SoulStatus conf_call_Network_reconfigure(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->reconfigure(c->plugin, a1));
}

static SoulStatus conf_call_Network_set_login_profile(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulStr a3;
    a3 = conf_str(c);
    SoulStr a4;
    a4 = conf_str(c);
    return conf_done(c, t->set_login_profile(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_Network_decode(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulBytes a3;
    a3 = conf_bytes(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->decode(c->plugin, a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Network_encode(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBytes a4;
    a4 = conf_bytes(c);
    uint32_t a5;
    a5 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->encode(c->plugin, a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Network_subscribe_http(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    const SoulHttpSpec *a1;
    { SoulHttpSpec *p1 = (SoulHttpSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_HttpSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->subscribe_http(c->plugin, a1, out));
}

static SoulStatus conf_call_Network_unsubscribe_http(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->unsubscribe_http(c->plugin, a1));
}

static SoulStatus conf_call_Network_http_write(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->http_write(c->plugin, a1, a2));
}

static SoulStatus conf_call_Network_http_close(ConfCall *c, const void *table) {
    const SoulNetwork *t = (const SoulNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->http_close(c->plugin, a1));
}

static SoulStatus conf_call_Slots_generator(ConfCall *c, const void *table) {
    const SoulSlots *t = (const SoulSlots *)table;
    const SoulGeneratorSpec *a1;
    { SoulGeneratorSpec *p1 = (SoulGeneratorSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_GeneratorSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->generator(c->plugin, a1));
}

static SoulStatus conf_call_Slots_populator(ConfCall *c, const void *table) {
    const SoulSlots *t = (const SoulSlots *)table;
    const SoulPopulatorSpec *a1;
    { SoulPopulatorSpec *p1 = (SoulPopulatorSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_PopulatorSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->populator(c->plugin, a1));
}

static SoulStatus conf_call_Slots_permissions(ConfCall *c, const void *table) {
    const SoulSlots *t = (const SoulSlots *)table;
    SoulPermissionFn a1;
    a1 = conf_cb_PermissionFn;
    const void *a2;
    a2 = conf_user(c);
    return conf_done(c, t->permissions(c->plugin, a1, a2));
}

static SoulStatus conf_call_Slots_player_data(ConfCall *c, const void *table) {
    const SoulSlots *t = (const SoulSlots *)table;
    const SoulPlayerDataSpec *a1;
    { SoulPlayerDataSpec *p1 = (SoulPlayerDataSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_PlayerDataSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->player_data(c->plugin, a1));
}

static SoulStatus conf_call_Slots_permissions_with_location(ConfCall *c, const void *table) {
    const SoulSlots *t = (const SoulSlots *)table;
    SoulPermissionWithLocationFn a1;
    a1 = conf_cb_PermissionWithLocationFn;
    const void *a2;
    a2 = conf_user(c);
    return conf_done(c, t->permissions_with_location(c->plugin, a1, a2));
}

static SoulStatus conf_call_Slots_mark_post_processing(ConfCall *c, const void *table) {
    const SoulSlots *t = (const SoulSlots *)table;
    const SoulGenChunk *a1;
    { SoulGenChunk *p1 = (SoulGenChunk *)conf_alloc(c, sizeof *p1);
    conf_fill_GenChunk(c, &(*p1));
    a1 = p1; }
    SoulItems_BlockPos a2;
    { SoulBlockPos *e5 = (SoulBlockPos *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_pos(c);
    a2.ptr = e5; a2.len = conf_count(c, 1); }
    return conf_done(c, t->mark_post_processing(c->plugin, a1, a2));
}

static SoulStatus conf_call_Slots_density_function(ConfCall *c, const void *table) {
    const SoulSlots *t = (const SoulSlots *)table;
    const SoulDensityFunctionSpec *a1;
    { SoulDensityFunctionSpec *p1 = (SoulDensityFunctionSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_DensityFunctionSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->density_function(c->plugin, a1));
}

static SoulStatus conf_call_Hosting_set_hosted(ConfCall *c, const void *table) {
    const SoulHosting *t = (const SoulHosting *)table;
    SoulItems_HostedPlugin a1;
    { SoulHostedPlugin *e1 = (SoulHostedPlugin *)conf_alloc(c, 1 * sizeof *e1);
    conf_fill_HostedPlugin(c, &e1[0]);
    a1.ptr = e1; a1.len = conf_count(c, 1); }
    return conf_done(c, t->set_hosted(c->plugin, a1));
}

static SoulStatus conf_call_Hosting_vanilla_server_jar(ConfCall *c, const void *table) {
    const SoulHosting *t = (const SoulHosting *)table;
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->vanilla_server_jar(c->plugin, out));
}

static SoulStatus conf_call_Hosting_reserve_entity_ids(ConfCall *c, const void *table) {
    const SoulHosting *t = (const SoulHosting *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->reserve_entity_ids(c->plugin, a1, out));
}

static SoulStatus conf_call_Hosting_add_child(ConfCall *c, const void *table) {
    const SoulHosting *t = (const SoulHosting *)table;
    const SoulChildPlugin *a1;
    { SoulChildPlugin *p1 = (SoulChildPlugin *)conf_alloc(c, sizeof *p1);
    conf_fill_ChildPlugin(c, &(*p1));
    a1 = p1; }
    struct { SoulPluginId v; uint8_t canary[CONF_CANARY]; } o;
    SoulPluginId *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add_child(c->plugin, a1, out));
}

static SoulStatus conf_call_Hosting_remove_child(ConfCall *c, const void *table) {
    const SoulHosting *t = (const SoulHosting *)table;
    SoulPluginId a1;
    a1 = conf_plugin(c);
    return conf_done(c, t->remove_child(c->plugin, a1));
}

static SoulStatus conf_call_Hosting_set_child_state(ConfCall *c, const void *table) {
    const SoulHosting *t = (const SoulHosting *)table;
    SoulPluginId a1;
    a1 = conf_plugin(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_child_state(c->plugin, a1, a2));
}

static SoulStatus conf_call_Hosting_set_hang_report(ConfCall *c, const void *table) {
    const SoulHosting *t = (const SoulHosting *)table;
    const SoulHangReport *a1;
    { SoulHangReport *p1 = (SoulHangReport *)conf_alloc(c, sizeof *p1);
    conf_fill_HangReport(c, &(*p1));
    a1 = conf_opt(c, p1); }
    return conf_done(c, t->set_hang_report(c->plugin, a1));
}

static SoulStatus conf_call_Bedrock_player(ConfCall *c, const void *table) {
    const SoulBedrock *t = (const SoulBedrock *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulListSink_BedrockPlayer sink = {(uint32_t)sizeof sink, c, conf_push_BedrockPlayer};
    const SoulListSink_BedrockPlayer *out = &sink;
    return conf_done(c, t->player(c->plugin, a1, out));
}

static SoulStatus conf_call_Bedrock_send_form(ConfCall *c, const void *table) {
    const SoulBedrock *t = (const SoulBedrock *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->send_form(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Loot_roll(ConfCall *c, const void *table) {
    const SoulLoot *t = (const SoulLoot *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulKey a2;
    a2 = conf_key(c);
    const SoulLootParams *a3;
    { SoulLootParams *p5 = (SoulLootParams *)conf_alloc(c, sizeof *p5);
    conf_fill_LootParams(c, &(*p5));
    a3 = p5; }
    SoulListSink_ItemStack sink = {(uint32_t)sizeof sink, c, conf_push_ItemStack};
    const SoulListSink_ItemStack *out = &sink;
    return conf_done(c, t->roll(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Raids_list(ConfCall *c, const void *table) {
    const SoulRaids *t = (const SoulRaids *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulListSink_RaidInfo sink = {(uint32_t)sizeof sink, c, conf_push_RaidInfo};
    const SoulListSink_RaidInfo *out = &sink;
    return conf_done(c, t->list(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Raids_raiders(ConfCall *c, const void *table) {
    const SoulRaids *t = (const SoulRaids *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->raiders(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Raids_heroes(ConfCall *c, const void *table) {
    const SoulRaids *t = (const SoulRaids *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->heroes(conf_ctx(c), a1, a2, out));
}

static SoulStatus conf_call_Raids_set_bad_omen(ConfCall *c, const void *table) {
    const SoulRaids *t = (const SoulRaids *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->set_bad_omen(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Maps_info(ConfCall *c, const void *table) {
    const SoulMaps *t = (const SoulMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { SoulMapInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulMapInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->info(c->plugin, a1, out));
}

static SoulStatus conf_call_Maps_set_info(ConfCall *c, const void *table) {
    const SoulMaps *t = (const SoulMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    const SoulMapInfo *a2;
    { SoulMapInfo *p3 = (SoulMapInfo *)conf_alloc(c, sizeof *p3);
    conf_fill_MapInfo(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_info(c->plugin, a1, a2));
}

static SoulStatus conf_call_Maps_create(ConfCall *c, const void *table) {
    const SoulMaps *t = (const SoulMaps *)table;
    SoulKey a1;
    a1 = conf_key(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a5;
    a5 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->create(c->plugin, a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Maps_colors(ConfCall *c, const void *table) {
    const SoulMaps *t = (const SoulMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulItemsMut_u8 a2;
    { uint8_t *e3 = (uint8_t *)conf_alloc(c, 4 * sizeof *e3);
    a2.ptr = e3; a2.len = conf_count(c, 4); }
    return conf_done(c, t->colors(c->plugin, a1, a2));
}

static SoulStatus conf_call_Maps_holders(ConfCall *c, const void *table) {
    const SoulMaps *t = (const SoulMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const SoulListSink_Uuid *out = &sink;
    return conf_done(c, t->holders(c->plugin, a1, out));
}

static SoulStatus conf_call_Maps_set_plugin_drawn(ConfCall *c, const void *table) {
    const SoulMaps *t = (const SoulMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->set_plugin_drawn(c->plugin, a1, a2));
}

static SoulStatus conf_call_Worldgen_transform(ConfCall *c, const void *table) {
    const SoulWorldgen *t = (const SoulWorldgen *)table;
    const SoulStructureTransformer *a1;
    { SoulStructureTransformer *p1 = (SoulStructureTransformer *)conf_alloc(c, sizeof *p1);
    conf_fill_StructureTransformer(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->transform(c->plugin, a1));
}

static SoulStatus conf_call_Client_bar_create(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    const SoulBarSpec *a1;
    { SoulBarSpec *p1 = (SoulBarSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_BarSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->bar_create(c->plugin, a1, out));
}

static SoulStatus conf_call_Client_bar_set(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const SoulBarSpec *a2;
    { SoulBarSpec *p3 = (SoulBarSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_BarSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->bar_set(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_bar_show(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulItems_Uuid a2;
    { SoulUuid *e3 = (SoulUuid *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_uuid(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->bar_show(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_bar_release(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->bar_release(c->plugin, a1));
}

static SoulStatus conf_call_Client_board_create(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->board_create(c->plugin, out));
}

static SoulStatus conf_call_Client_board_objective(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const SoulObjectiveSpec *a2;
    { SoulObjectiveSpec *p3 = (SoulObjectiveSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ObjectiveSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->board_objective(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_board_objective_remove(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->board_objective_remove(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_board_display(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->board_display(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_board_score(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    const SoulScoreSpec *a4;
    { SoulScoreSpec *p7 = (SoulScoreSpec *)conf_alloc(c, sizeof *p7);
    conf_fill_ScoreSpec(c, &(*p7));
    a4 = p7; }
    return conf_done(c, t->board_score(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_Client_board_score_reset(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->board_score_reset(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_board_team(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const SoulTeamSpec *a2;
    { SoulTeamSpec *p3 = (SoulTeamSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_TeamSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->board_team(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_board_team_remove(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->board_team_remove(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_board_team_members(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulStr a2;
    a2 = conf_str(c);
    SoulItems_Str a3;
    { SoulStr *e5 = (SoulStr *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_str(c);
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    SoulBool a4;
    a4 = conf_bool(c);
    return conf_done(c, t->board_team_members(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_Client_board_show(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->board_show(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_board_release(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->board_release(c->plugin, a1));
}

static SoulStatus conf_call_Client_set_border(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulClientBorder *a2;
    { SoulClientBorder *p3 = (SoulClientBorder *)conf_alloc(c, sizeof *p3);
    conf_fill_ClientBorder(c, &(*p3));
    a2 = conf_opt(c, p3); }
    return conf_done(c, t->set_border(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_animate(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    const SoulAnimationSpec *a2;
    { SoulAnimationSpec *p3 = (SoulAnimationSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_AnimationSpec(c, &(*p3));
    a2 = p3; }
    SoulItems_Uuid a3;
    { SoulUuid *e7 = (SoulUuid *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = conf_uuid(c);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->animate(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_block_damage(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulItems_Uuid a5;
    { SoulUuid *e9 = (SoulUuid *)conf_alloc(c, 1 * sizeof *e9);
    e9[0] = conf_uuid(c);
    a5.ptr = e9; a5.len = conf_count(c, 1); }
    return conf_done(c, t->block_damage(c->plugin, a1, a2, a3, a4, a5));
}

static SoulStatus conf_call_Client_level_event(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    const SoulLevelEventSpec *a2;
    { SoulLevelEventSpec *p3 = (SoulLevelEventSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_LevelEventSpec(c, &(*p3));
    a2 = p3; }
    SoulItems_Uuid a3;
    { SoulUuid *e7 = (SoulUuid *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = conf_uuid(c);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->level_event(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_show_health(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    float a2;
    a2 = (float)conf_float(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    float a4;
    a4 = (float)conf_float(c);
    return conf_done(c, t->show_health(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_Client_show_experience(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    float a2;
    a2 = (float)conf_float(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->show_experience(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_Client_show_effect(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    const SoulShownEffect *a3;
    { SoulShownEffect *p5 = (SoulShownEffect *)conf_alloc(c, sizeof *p5);
    conf_fill_ShownEffect(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->show_effect(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_hide_effect(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulKey a3;
    a3 = conf_key(c);
    return conf_done(c, t->hide_effect(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_camera(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->camera(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_clear_title(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->clear_title(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_show_screen(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->show_screen(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_look_at(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulLookSpec *a2;
    { SoulLookSpec *p3 = (SoulLookSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_LookSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->look_at(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_show_op_level(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->show_op_level(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_show_block_entity(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulBlockPos a2;
    a2 = conf_pos(c);
    SoulKey a3;
    a3 = conf_key(c);
    SoulBytes a4;
    a4 = conf_bytes(c);
    return conf_done(c, t->show_block_entity(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_Client_fake_spawn(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    const SoulFakeEntitySpec *a1;
    { SoulFakeEntitySpec *p1 = (SoulFakeEntitySpec *)conf_alloc(c, sizeof *p1);
    conf_fill_FakeEntitySpec(c, &(*p1));
    a1 = p1; }
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->fake_spawn(c->plugin, a1, out));
}

static SoulStatus conf_call_Client_fake_move(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    const SoulLocation *a2;
    { SoulLocation *p3 = (SoulLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->fake_move(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_fake_data(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->fake_data(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_fake_equipment(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulItems_EquipmentItem a2;
    { SoulEquipmentItem *e3 = (SoulEquipmentItem *)conf_alloc(c, 1 * sizeof *e3);
    conf_fill_EquipmentItem(c, &e3[0]);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    return conf_done(c, t->fake_equipment(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_fake_show(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulItems_Uuid a2;
    { SoulUuid *e3 = (SoulUuid *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_uuid(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->fake_show(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_fake_remove(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->fake_remove(c->plugin, a1));
}

static SoulStatus conf_call_Client_tab_entry(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    const SoulTabEntry *a1;
    { SoulTabEntry *p1 = (SoulTabEntry *)conf_alloc(c, sizeof *p1);
    conf_fill_TabEntry(c, &(*p1));
    a1 = p1; }
    SoulItems_Uuid a2;
    { SoulUuid *e5 = (SoulUuid *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_uuid(c);
    a2.ptr = e5; a2.len = conf_count(c, 1); }
    return conf_done(c, t->tab_entry(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_tab_remove(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItems_Uuid a2;
    { SoulUuid *e3 = (SoulUuid *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_uuid(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    return conf_done(c, t->tab_remove(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_tab_listed(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->tab_listed(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_map_update(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    const SoulMapUpdate *a2;
    { SoulMapUpdate *p3 = (SoulMapUpdate *)conf_alloc(c, sizeof *p3);
    conf_fill_MapUpdate(c, &(*p3));
    a2 = p3; }
    SoulItems_Uuid a3;
    { SoulUuid *e7 = (SoulUuid *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = conf_uuid(c);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->map_update(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_store_cookie(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->store_cookie(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_server_links(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulItems_ServerLink a2;
    { SoulServerLink *e3 = (SoulServerLink *)conf_alloc(c, 1 * sizeof *e3);
    conf_fill_ServerLink(c, &e3[0]);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    return conf_done(c, t->server_links(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_chat_completions(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulItems_Str a3;
    { SoulStr *e5 = (SoulStr *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_str(c);
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    return conf_done(c, t->chat_completions(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Client_request_cookie(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->request_cookie(c->plugin, a1, a2));
}

static SoulStatus conf_call_Client_entity_view(ConfCall *c, const void *table) {
    const SoulClient *t = (const SoulClient *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->entity_view(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Structures_load(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    SoulBytes a1;
    a1 = conf_bytes(c);
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->load(c->plugin, a1, out));
}

static SoulStatus conf_call_Structures_save(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->save(c->plugin, a1, out));
}

static SoulStatus conf_call_Structures_find(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    SoulStr a1;
    a1 = conf_str(c);
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->find(c->plugin, a1, out));
}

static SoulStatus conf_call_Structures_capture(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulBlockBox a2;
    conf_fill_BlockBox(c, &a2);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->capture(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Structures_place(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const SoulPlaceSpec *a3;
    { SoulPlaceSpec *p5 = (SoulPlaceSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_PlaceSpec(c, &(*p5));
    a3 = p5; }
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->place(conf_ctx(c), a1, a2, a3, out));
}

static SoulStatus conf_call_Structures_info(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { SoulTemplateInfo v; uint8_t canary[CONF_CANARY]; } o;
    SoulTemplateInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->info(c->plugin, a1, out));
}

static SoulStatus conf_call_Structures_release(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release(c->plugin, a1));
}

static SoulStatus conf_call_Structures_store(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    SoulStr a1;
    a1 = conf_str(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->store(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Structures_forget(ConfCall *c, const void *table) {
    const SoulStructures *t = (const SoulStructures *)table;
    SoulStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->forget(c->plugin, a1, a2));
}

static SoulStatus conf_call_Trim_world(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    struct { SoulTrimWorld v; uint8_t canary[CONF_CANARY]; } o;
    SoulTrimWorld *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->world(c->plugin, a1, out));
}

static SoulStatus conf_call_Trim_generator(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->generator(c->plugin, a1, out));
}

static SoulStatus conf_call_Trim_dimension(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->dimension(c->plugin, a1, out));
}

static SoulStatus conf_call_Trim_regions(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulListSink_TrimRegion sink = {(uint32_t)sizeof sink, c, conf_push_TrimRegion};
    const SoulListSink_TrimRegion *out = &sink;
    return conf_done(c, t->regions(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Trim_scan_region(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int64_t a4;
    a4 = (int64_t)conf_int(c, sizeof(int64_t));
    SoulListSink_TrimChunk sink = {(uint32_t)sizeof sink, c, conf_push_TrimChunk};
    const SoulListSink_TrimChunk *out = &sink;
    return conf_done(c, t->scan_region(c->plugin, a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Trim_places(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulListSink_TrimArea sink = {(uint32_t)sizeof sink, c, conf_push_TrimArea};
    const SoulListSink_TrimArea *out = &sink;
    return conf_done(c, t->places(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Trim_poi_places(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    SoulListSink_TrimArea sink = {(uint32_t)sizeof sink, c, conf_push_TrimArea};
    const SoulListSink_TrimArea *out = &sink;
    return conf_done(c, t->poi_places(c->plugin, a1, a2, a3, a4, out));
}

static SoulStatus conf_call_Trim_run_create(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->run_create(c->plugin, a1, out));
}

static SoulStatus conf_call_Trim_runs(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->runs(c->plugin, a1, out));
}

static SoulStatus conf_call_Trim_run_info(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { SoulTrimRun v; uint8_t canary[CONF_CANARY]; } o;
    SoulTrimRun *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->run_info(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Trim_run_read(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->run_read(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Trim_run_write(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->run_write(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Trim_run_remove(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->run_remove(c->plugin, a1, a2));
}

static SoulStatus conf_call_Trim_remove(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulItems_i64 a3;
    { int64_t *e5 = (int64_t *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = (int64_t)conf_int(c, sizeof(int64_t));
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    SoulItems_u64 a4;
    { uint64_t *e9 = (uint64_t *)conf_alloc(c, 1 * sizeof *e9);
    e9[0] = (uint64_t)conf_uint(c, sizeof(uint64_t));
    a4.ptr = e9; a4.len = conf_count(c, 1); }
    int64_t a5;
    a5 = (int64_t)conf_int(c, sizeof(int64_t));
    struct { SoulTrimRemoved v; uint8_t canary[CONF_CANARY]; } o;
    SoulTrimRemoved *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->remove(c->plugin, a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Trim_undo_files(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->undo_files(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Trim_restore(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulWorldHandle a1;
    a1 = conf_world(c);
    SoulStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { SoulTrimRestored v; uint8_t canary[CONF_CANARY]; } o;
    SoulTrimRestored *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->restore(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Trim_backup(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->backup(c->plugin, a1));
}

static SoulStatus conf_call_Trim_busy(ConfCall *c, const void *table) {
    const SoulTrim *t = (const SoulTrim *)table;
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->busy(c->plugin, out));
}

static SoulStatus conf_call_Services_placeholder_register(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulPlaceholderSpec *a1;
    { SoulPlaceholderSpec *p1 = (SoulPlaceholderSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_PlaceholderSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->placeholder_register(c->plugin, a1));
}

static SoulStatus conf_call_Services_placeholder_unregister(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->placeholder_unregister(c->plugin, a1));
}

static SoulStatus conf_call_Services_placeholder_resolve(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulUuid *a1;
    { SoulUuid *p1 = (SoulUuid *)conf_alloc(c, sizeof *p1);
    (*p1) = conf_uuid(c);
    a1 = conf_opt(c, p1); }
    SoulStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->placeholder_resolve(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Services_placeholder_value(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    const SoulUuid *a3;
    { SoulUuid *p5 = (SoulUuid *)conf_alloc(c, sizeof *p5);
    (*p5) = conf_uuid(c);
    a3 = conf_opt(c, p5); }
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->placeholder_value(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Services_economy_register(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulEconomySpec *a1;
    { SoulEconomySpec *p1 = (SoulEconomySpec *)conf_alloc(c, sizeof *p1);
    conf_fill_EconomySpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->economy_register(c->plugin, a1));
}

static SoulStatus conf_call_Services_economy_unregister(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    return conf_done(c, t->economy_unregister(c->plugin));
}

static SoulStatus conf_call_Services_economy_has_account(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->economy_has_account(c->plugin, a1, out));
}

static SoulStatus conf_call_Services_economy_create_account(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->economy_create_account(c->plugin, a1));
}

static SoulStatus conf_call_Services_economy_balance(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    SoulStr a2;
    a2 = conf_str(c);
    struct { double v; uint8_t canary[CONF_CANARY]; } o;
    double *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->economy_balance(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Services_economy_change(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulUuid a3;
    a3 = conf_uuid(c);
    SoulStr a4;
    a4 = conf_str(c);
    double a5;
    a5 = (double)conf_float(c);
    struct { SoulEconomyResult v; uint8_t canary[CONF_CANARY]; } o;
    SoulEconomyResult *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->economy_change(c->plugin, a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Services_economy_text(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStr a2;
    a2 = conf_str(c);
    double a3;
    a3 = (double)conf_float(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->economy_text(c->plugin, a1, a2, a3, out));
}

static SoulStatus conf_call_Services_economy_digits(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->economy_digits(c->plugin, out));
}

static SoulStatus conf_call_Services_groups_register(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulGroupsSpec *a1;
    { SoulGroupsSpec *p1 = (SoulGroupsSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_GroupsSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->groups_register(c->plugin, a1));
}

static SoulStatus conf_call_Services_groups_unregister(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    return conf_done(c, t->groups_unregister(c->plugin));
}

static SoulStatus conf_call_Services_groups_list(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulUuid *a1;
    { SoulUuid *p1 = (SoulUuid *)conf_alloc(c, sizeof *p1);
    (*p1) = conf_uuid(c);
    a1 = conf_opt(c, p1); }
    SoulStr a2;
    a2 = conf_str(c);
    SoulListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const SoulListSink_Str *out = &sink;
    return conf_done(c, t->groups_list(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Services_groups_value(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulUuid *a1;
    { SoulUuid *p1 = (SoulUuid *)conf_alloc(c, sizeof *p1);
    (*p1) = conf_uuid(c);
    a1 = conf_opt(c, p1); }
    SoulStr a2;
    a2 = conf_str(c);
    SoulStr a3;
    a3 = conf_str(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulStr a5;
    a5 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->groups_value(c->plugin, a1, a2, a3, a4, a5, out));
}

static SoulStatus conf_call_Services_groups_listen(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulGroupsListener *a1;
    { SoulGroupsListener *p1 = (SoulGroupsListener *)conf_alloc(c, sizeof *p1);
    conf_fill_GroupsListener(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->groups_listen(c->plugin, a1));
}

static SoulStatus conf_call_Services_groups_changed(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulUuid *a1;
    { SoulUuid *p1 = (SoulUuid *)conf_alloc(c, sizeof *p1);
    (*p1) = conf_uuid(c);
    a1 = conf_opt(c, p1); }
    SoulStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->groups_changed(c->plugin, a1, a2));
}

static SoulStatus conf_call_Services_protection_register(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulProtectionSpec *a1;
    { SoulProtectionSpec *p1 = (SoulProtectionSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_ProtectionSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->protection_register(c->plugin, a1));
}

static SoulStatus conf_call_Services_protection_unregister(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    return conf_done(c, t->protection_unregister(c->plugin));
}

static SoulStatus conf_call_Services_may(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    const SoulProtectionQuery *a1;
    { SoulProtectionQuery *p1 = (SoulProtectionQuery *)conf_alloc(c, sizeof *p1);
    conf_fill_ProtectionQuery(c, &(*p1));
    a1 = p1; }
    struct { SoulBool v; uint8_t canary[CONF_CANARY]; } o;
    SoulBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->may(c->plugin, a1, out));
}

static SoulStatus conf_call_Services_providers(ConfCall *c, const void *table) {
    const SoulServices *t = (const SoulServices *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulListSink_ServiceProvider sink = {(uint32_t)sizeof sink, c, conf_push_ServiceProvider};
    const SoulListSink_ServiceProvider *out = &sink;
    return conf_done(c, t->providers(c->plugin, a1, out));
}

static SoulStatus conf_call_Audio_provider_register(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    const SoulAudioSpec *a1;
    { SoulAudioSpec *p1 = (SoulAudioSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_AudioSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->provider_register(c->plugin, a1));
}

static SoulStatus conf_call_Audio_provider_unregister(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    return conf_done(c, t->provider_unregister(c->plugin));
}

static SoulStatus conf_call_Audio_distance(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    struct { double v; uint8_t canary[CONF_CANARY]; } o;
    double *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->distance(c->plugin, out));
}

static SoulStatus conf_call_Audio_open(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    const SoulAudioChannelSpec *a1;
    { SoulAudioChannelSpec *p1 = (SoulAudioChannelSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_AudioChannelSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open(c->plugin, a1, out));
}

static SoulStatus conf_call_Audio_update(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const SoulAudioChannelSpec *a2;
    { SoulAudioChannelSpec *p3 = (SoulAudioChannelSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_AudioChannelSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->update(c->plugin, a1, a2));
}

static SoulStatus conf_call_Audio_target(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulUuid a2;
    a2 = conf_uuid(c);
    SoulBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->target(c->plugin, a1, a2, a3));
}

static SoulStatus conf_call_Audio_frame(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    SoulBytes a3;
    a3 = conf_bytes(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->frame(c->plugin, a1, a2, a3, a4));
}

static SoulStatus conf_call_Audio_close(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->close(c->plugin, a1));
}

static SoulStatus conf_call_Audio_codec_open(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->codec_open(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Audio_codec(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    SoulBytes a2;
    a2 = conf_bytes(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->codec(c->plugin, a1, a2, out));
}

static SoulStatus conf_call_Audio_category(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    const SoulAudioCategorySpec *a1;
    { SoulAudioCategorySpec *p1 = (SoulAudioCategorySpec *)conf_alloc(c, sizeof *p1);
    conf_fill_AudioCategorySpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->category(c->plugin, a1));
}

static SoulStatus conf_call_Audio_category_remove(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->category_remove(c->plugin, a1));
}

static SoulStatus conf_call_Audio_voice_state(ConfCall *c, const void *table) {
    const SoulAudio *t = (const SoulAudio *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    struct { SoulAudioVoiceState v; uint8_t canary[CONF_CANARY]; } o;
    SoulAudioVoiceState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->voice_state(c->plugin, a1, out));
}

static SoulStatus conf_call_FakePlayers_place(ConfCall *c, const void *table) {
    const SoulFakePlayers *t = (const SoulFakePlayers *)table;
    const SoulFakePlayerSpec *a1;
    { SoulFakePlayerSpec *p1 = (SoulFakePlayerSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_FakePlayerSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->place(conf_ctx(c), a1));
}

static SoulStatus conf_call_FakePlayers_remove(ConfCall *c, const void *table) {
    const SoulFakePlayers *t = (const SoulFakePlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->remove(conf_ctx(c), a1));
}

static SoulStatus conf_call_FakePlayers_take_packet(ConfCall *c, const void *table) {
    const SoulFakePlayers *t = (const SoulFakePlayers *)table;
    SoulUuid a1;
    a1 = conf_uuid(c);
    const SoulByteSink *out = conf_bytesink(c);
    return conf_done(c, t->take_packet(conf_ctx(c), a1, out));
}

static SoulStatus conf_call_Translations_add(ConfCall *c, const void *table) {
    const SoulTranslations *t = (const SoulTranslations *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->add(c->plugin, a1, a2));
}

static SoulStatus conf_call_Translations_set_default_locale(ConfCall *c, const void *table) {
    const SoulTranslations *t = (const SoulTranslations *)table;
    SoulStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->set_default_locale(c->plugin, a1));
}

static SoulStatus conf_call_Translations_clear(ConfCall *c, const void *table) {
    const SoulTranslations *t = (const SoulTranslations *)table;
    return conf_done(c, t->clear(c->plugin));
}

static SoulStatus conf_call_Translations_pattern(ConfCall *c, const void *table) {
    const SoulTranslations *t = (const SoulTranslations *)table;
    SoulStr a1;
    a1 = conf_str(c);
    SoulStr a2;
    a2 = conf_str(c);
    SoulStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->pattern(c->plugin, a1, a2, out));
}

#define CONF_INTERFACES 35
static const ConfInterface conf_interfaces[CONF_INTERFACES] = {
    {"hybrid.lifecycle", SOUL_LIFECYCLE_MAJOR, SOUL_LIFECYCLE_MINOR, sizeof(SoulLifecycle), CONF_TIER_CORE},
    {"hybrid.data", SOUL_DATA_MAJOR, SOUL_DATA_MINOR, sizeof(SoulData), CONF_TIER_CORE},
    {"hybrid.events", SOUL_EVENTS_MAJOR, SOUL_EVENTS_MINOR, sizeof(SoulEvents), CONF_TIER_CORE},
    {"hybrid.commands", SOUL_COMMANDS_MAJOR, SOUL_COMMANDS_MINOR, sizeof(SoulCommands), CONF_TIER_CORE},
    {"hybrid.players", SOUL_PLAYERS_MAJOR, SOUL_PLAYERS_MINOR, sizeof(SoulPlayers), CONF_TIER_CORE},
    {"hybrid.scoreboard", SOUL_SCOREBOARD_MAJOR, SOUL_SCOREBOARD_MINOR, sizeof(SoulScoreboard), CONF_TIER_COMMON},
    {"hybrid.bossbars", SOUL_BOSS_BARS_MAJOR, SOUL_BOSS_BARS_MINOR, sizeof(SoulBossBars), CONF_TIER_COMMON},
    {"hybrid.server", SOUL_SERVER_MAJOR, SOUL_SERVER_MINOR, sizeof(SoulServer), CONF_TIER_CORE},
    {"hybrid.entities", SOUL_ENTITIES_MAJOR, SOUL_ENTITIES_MINOR, sizeof(SoulEntities), CONF_TIER_COMMON},
    {"hybrid.ai", SOUL_AI_MAJOR, SOUL_AI_MINOR, sizeof(SoulAi), CONF_TIER_COMMON},
    {"hybrid.worlds", SOUL_WORLDS_MAJOR, SOUL_WORLDS_MINOR, sizeof(SoulWorlds), CONF_TIER_CORE},
    {"hybrid.blocks", SOUL_BLOCKS_MAJOR, SOUL_BLOCKS_MINOR, sizeof(SoulBlocks), CONF_TIER_COMMON},
    {"hybrid.chunks", SOUL_CHUNKS_MAJOR, SOUL_CHUNKS_MINOR, sizeof(SoulChunks), CONF_TIER_COMMON},
    {"hybrid.items", SOUL_ITEMS_MAJOR, SOUL_ITEMS_MINOR, sizeof(SoulItems), CONF_TIER_COMMON},
    {"hybrid.inventories", SOUL_INVENTORIES_MAJOR, SOUL_INVENTORIES_MINOR, sizeof(SoulInventories), CONF_TIER_COMMON},
    {"hybrid.menu_targets", SOUL_MENU_TARGETS_MAJOR, SOUL_MENU_TARGETS_MINOR, sizeof(SoulMenuTargets), CONF_TIER_COMMON},
    {"hybrid.menu_storage", SOUL_MENU_STORAGE_MAJOR, SOUL_MENU_STORAGE_MINOR, sizeof(SoulMenuStorage), CONF_TIER_COMMON},
    {"hybrid.recipes", SOUL_RECIPES_MAJOR, SOUL_RECIPES_MINOR, sizeof(SoulRecipes), CONF_TIER_COMMON},
    {"hybrid.advancements", SOUL_ADVANCEMENTS_MAJOR, SOUL_ADVANCEMENTS_MINOR, sizeof(SoulAdvancements), CONF_TIER_COMMON},
    {"hybrid.scheduler", SOUL_SCHEDULER_MAJOR, SOUL_SCHEDULER_MINOR, sizeof(SoulScheduler), CONF_TIER_CORE},
    {"hybrid.network", SOUL_NETWORK_MAJOR, SOUL_NETWORK_MINOR, sizeof(SoulNetwork), CONF_TIER_COMMON},
    {"hybrid.slots", SOUL_SLOTS_MAJOR, SOUL_SLOTS_MINOR, sizeof(SoulSlots), CONF_TIER_COMMON},
    {"hybrid.hosting", SOUL_HOSTING_MAJOR, SOUL_HOSTING_MINOR, sizeof(SoulHosting), CONF_TIER_EXTENSION},
    {"hybrid.bedrock", SOUL_BEDROCK_MAJOR, SOUL_BEDROCK_MINOR, sizeof(SoulBedrock), CONF_TIER_EXTENSION},
    {"hybrid.loot", SOUL_LOOT_MAJOR, SOUL_LOOT_MINOR, sizeof(SoulLoot), CONF_TIER_COMMON},
    {"hybrid.raids", SOUL_RAIDS_MAJOR, SOUL_RAIDS_MINOR, sizeof(SoulRaids), CONF_TIER_COMMON},
    {"hybrid.maps", SOUL_MAPS_MAJOR, SOUL_MAPS_MINOR, sizeof(SoulMaps), CONF_TIER_COMMON},
    {"hybrid.worldgen", SOUL_WORLDGEN_MAJOR, SOUL_WORLDGEN_MINOR, sizeof(SoulWorldgen), CONF_TIER_COMMON},
    {"hybrid.client", SOUL_CLIENT_MAJOR, SOUL_CLIENT_MINOR, sizeof(SoulClient), CONF_TIER_COMMON},
    {"hybrid.structures", SOUL_STRUCTURES_MAJOR, SOUL_STRUCTURES_MINOR, sizeof(SoulStructures), CONF_TIER_COMMON},
    {"hybrid.trim", SOUL_TRIM_MAJOR, SOUL_TRIM_MINOR, sizeof(SoulTrim), CONF_TIER_EXTENSION},
    {"hybrid.services", SOUL_SERVICES_MAJOR, SOUL_SERVICES_MINOR, sizeof(SoulServices), CONF_TIER_COMMON},
    {"hybrid.audio", SOUL_AUDIO_MAJOR, SOUL_AUDIO_MINOR, sizeof(SoulAudio), CONF_TIER_EXTENSION},
    {"hybrid.fakeplayers", SOUL_FAKE_PLAYERS_MAJOR, SOUL_FAKE_PLAYERS_MINOR, sizeof(SoulFakePlayers), CONF_TIER_COMMON},
    {"hybrid.translations", SOUL_TRANSLATIONS_MAJOR, SOUL_TRANSLATIONS_MINOR, sizeof(SoulTranslations), CONF_TIER_COMMON},
};

#define CONF_FUNCTIONS 639
static const ConfFunction conf_functions[CONF_FUNCTIONS] = {
    {0, "data_dir", offsetof(SoulLifecycle, data_dir), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_OUT, conf_call_Lifecycle_data_dir},
    {0, "plugins", offsetof(SoulLifecycle, plugins), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_LIST_OUT, conf_call_Lifecycle_plugins},
    {0, "provide_service", offsetof(SoulLifecycle, provide_service), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Lifecycle_provide_service},
    {0, "withdraw_service", offsetof(SoulLifecycle, withdraw_service), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Lifecycle_withdraw_service},
    {0, "find_service", offsetof(SoulLifecycle, find_service), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Lifecycle_find_service},
    {0, "keep_awake", offsetof(SoulLifecycle, keep_awake), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Lifecycle_keep_awake},
    {1, "config_load", offsetof(SoulData, config_load), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_load},
    {1, "config_string", offsetof(SoulData, config_string), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Data_config_string},
    {1, "config_int", offsetof(SoulData, config_int), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_int},
    {1, "config_float", offsetof(SoulData, config_float), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_float},
    {1, "config_bool", offsetof(SoulData, config_bool), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_bool},
    {1, "config_toml", offsetof(SoulData, config_toml), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Data_config_toml},
    {1, "config_set", offsetof(SoulData, config_set), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_set},
    {1, "config_save", offsetof(SoulData, config_save), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Data_config_save},
    {1, "server_rule", offsetof(SoulData, server_rule), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Data_server_rule},
    {1, "key", offsetof(SoulData, key), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_key},
    {1, "key_name", offsetof(SoulData, key_name), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_OUT, conf_call_Data_key_name},
    {1, "registry_entries", offsetof(SoulData, registry_entries), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Data_registry_entries},
    {1, "registry_entry", offsetof(SoulData, registry_entry), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Data_registry_entry},
    {1, "registry_tags", offsetof(SoulData, registry_tags), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Data_registry_tags},
    {1, "tag_entries", offsetof(SoulData, tag_entries), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Data_tag_entries},
    {1, "data_pack_dir", offsetof(SoulData, data_pack_dir), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Data_data_pack_dir},
    {1, "data_packs", offsetof(SoulData, data_packs), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Data_data_packs},
    {1, "block_type", offsetof(SoulData, block_type), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_block_type},
    {1, "item_type", offsetof(SoulData, item_type), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_item_type},
    {1, "block_state_info", offsetof(SoulData, block_state_info), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_block_state_info},
    {1, "entity_type", offsetof(SoulData, entity_type), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_entity_type},
    {1, "attribute", offsetof(SoulData, attribute), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_attribute},
    {1, "modify_registry", offsetof(SoulData, modify_registry), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Data_modify_registry},
    {1, "game", offsetof(SoulData, game), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_LIST_OUT, conf_call_Data_game},
    {2, "subscribe", offsetof(SoulEvents, subscribe), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Events_subscribe},
    {2, "unsubscribe", offsetof(SoulEvents, unsubscribe), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Events_unsubscribe},
    {2, "kind_of", offsetof(SoulEvents, kind_of), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Events_kind_of},
    {2, "fire", offsetof(SoulEvents, fire), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Events_fire},
    {2, "fired_kinds", offsetof(SoulEvents, fired_kinds), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_LIST_OUT, conf_call_Events_fired_kinds},
    {2, "take_stages", offsetof(SoulEvents, take_stages), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Events_take_stages},
    {2, "fire_voice", offsetof(SoulEvents, fire_voice), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Events_fire_voice},
    {2, "set_armed", offsetof(SoulEvents, set_armed), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Events_set_armed},
    {3, "add", offsetof(SoulCommands, add), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Commands_add},
    {3, "run_console", offsetof(SoulCommands, run_console), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Commands_run_console},
    {3, "update", offsetof(SoulCommands, update), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Commands_update},
    {3, "register_permission", offsetof(SoulCommands, register_permission), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Commands_register_permission},
    {3, "has_permission", offsetof(SoulCommands, has_permission), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Commands_has_permission},
    {3, "run", offsetof(SoulCommands, run), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Commands_run},
    {3, "server_commands", offsetof(SoulCommands, server_commands), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Commands_server_commands},
    {3, "grant", offsetof(SoulCommands, grant), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Commands_grant},
    {3, "revoke", offsetof(SoulCommands, revoke), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Commands_revoke},
    {3, "remove", offsetof(SoulCommands, remove), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Commands_remove},
    {3, "storage", offsetof(SoulCommands, storage), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_BYTES_OUT, conf_call_Commands_storage},
    {3, "set_storage", offsetof(SoulCommands, set_storage), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Commands_set_storage},
    {3, "storage_keys", offsetof(SoulCommands, storage_keys), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Commands_storage_keys},
    {3, "answer", offsetof(SoulCommands, answer), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Commands_answer},
    {3, "hold_answer", offsetof(SoulCommands, hold_answer), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Commands_hold_answer},
    {3, "release_answer", offsetof(SoulCommands, release_answer), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Commands_release_answer},
    {4, "online", offsetof(SoulPlayers, online), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_online},
    {4, "find", offsetof(SoulPlayers, find), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_find},
    {4, "name", offsetof(SoulPlayers, name), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Players_name},
    {4, "info", offsetof(SoulPlayers, info), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_info},
    {4, "client", offsetof(SoulPlayers, client), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_client},
    {4, "send_message", offsetof(SoulPlayers, send_message), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_send_message},
    {4, "send_action_bar", offsetof(SoulPlayers, send_action_bar), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_send_action_bar},
    {4, "send_title", offsetof(SoulPlayers, send_title), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_title},
    {4, "set_tab_list", offsetof(SoulPlayers, set_tab_list), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_set_tab_list},
    {4, "play_sound", offsetof(SoulPlayers, play_sound), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_play_sound},
    {4, "stop_sound", offsetof(SoulPlayers, stop_sound), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_stop_sound},
    {4, "spawn_particle", offsetof(SoulPlayers, spawn_particle), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_spawn_particle},
    {4, "kick", offsetof(SoulPlayers, kick), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_kick},
    {4, "transfer", offsetof(SoulPlayers, transfer), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_transfer},
    {4, "move_to", offsetof(SoulPlayers, move_to), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_move_to},
    {4, "saved_data", offsetof(SoulPlayers, saved_data), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_BYTES_OUT, conf_call_Players_saved_data},
    {4, "save_data", offsetof(SoulPlayers, save_data), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_save_data},
    {4, "state", offsetof(SoulPlayers, state), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX, conf_call_Players_state},
    {4, "statistic", offsetof(SoulPlayers, statistic), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_statistic},
    {4, "set_statistic", offsetof(SoulPlayers, set_statistic), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_set_statistic},
    {4, "advancement_done", offsetof(SoulPlayers, advancement_done), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_advancement_done},
    {4, "set_advancement", offsetof(SoulPlayers, set_advancement), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_set_advancement},
    {4, "set_entity_hidden", offsetof(SoulPlayers, set_entity_hidden), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_set_entity_hidden},
    {4, "show_dialog", offsetof(SoulPlayers, show_dialog), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_show_dialog},
    {4, "clear_dialog", offsetof(SoulPlayers, clear_dialog), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_clear_dialog},
    {4, "chat", offsetof(SoulPlayers, chat), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_chat},
    {4, "send_block_changes", offsetof(SoulPlayers, send_block_changes), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_block_changes},
    {4, "send_sign", offsetof(SoulPlayers, send_sign), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_sign},
    {4, "send_equipment", offsetof(SoulPlayers, send_equipment), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_equipment},
    {4, "push_resource_pack", offsetof(SoulPlayers, push_resource_pack), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_push_resource_pack},
    {4, "pop_resource_pack", offsetof(SoulPlayers, pop_resource_pack), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_pop_resource_pack},
    {4, "set_list_name", offsetof(SoulPlayers, set_list_name), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_set_list_name},
    {4, "set_list_order", offsetof(SoulPlayers, set_list_order), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_set_list_order},
    {4, "cooldown", offsetof(SoulPlayers, cooldown), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_cooldown},
    {4, "set_cooldown", offsetof(SoulPlayers, set_cooldown), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_set_cooldown},
    {4, "open_book", offsetof(SoulPlayers, open_book), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Players_open_book},
    {4, "open_sign", offsetof(SoulPlayers, open_sign), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_open_sign},
    {4, "play_times", offsetof(SoulPlayers, play_times), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_play_times},
    {4, "set_profile", offsetof(SoulPlayers, set_profile), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_set_profile},
    {4, "open_merchant", offsetof(SoulPlayers, open_merchant), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_open_merchant},
    {4, "sent_chunks", offsetof(SoulPlayers, sent_chunks), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Players_sent_chunks},
    {4, "position", offsetof(SoulPlayers, position), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_position},
    {4, "positions", offsetof(SoulPlayers, positions), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_positions},
    {4, "set_display_name", offsetof(SoulPlayers, set_display_name), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_set_display_name},
    {4, "profile_properties", offsetof(SoulPlayers, profile_properties), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Players_profile_properties},
    {4, "load_data", offsetof(SoulPlayers, load_data), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_load_data},
    {4, "refresh", offsetof(SoulPlayers, refresh), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_refresh},
    {4, "save_live", offsetof(SoulPlayers, save_live), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_save_live},
    {4, "known", offsetof(SoulPlayers, known), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_known},
    {4, "send_chat", offsetof(SoulPlayers, send_chat), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_chat},
    {4, "delete_chat", offsetof(SoulPlayers, delete_chat), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_delete_chat},
    {4, "resend_inventory", offsetof(SoulPlayers, resend_inventory), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_resend_inventory},
    {4, "request_respawn", offsetof(SoulPlayers, request_respawn), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_request_respawn},
    {4, "spectator_target", offsetof(SoulPlayers, spectator_target), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX, conf_call_Players_spectator_target},
    {4, "move_now", offsetof(SoulPlayers, move_now), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Players_move_now},
    {4, "hidden_by_default", offsetof(SoulPlayers, hidden_by_default), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_hidden_by_default},
    {4, "item_use_hand", offsetof(SoulPlayers, item_use_hand), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_item_use_hand},
    {4, "find_known", offsetof(SoulPlayers, find_known), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Players_find_known},
    {4, "lookup_profile", offsetof(SoulPlayers, lookup_profile), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Players_lookup_profile},
    {4, "click_callback", offsetof(SoulPlayers, click_callback), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Players_click_callback},
    {4, "display_name", offsetof(SoulPlayers, display_name), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Players_display_name},
    {4, "list_name", offsetof(SoulPlayers, list_name), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Players_list_name},
    {5, "objective_add", offsetof(SoulScoreboard, objective_add), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_add},
    {5, "objective_remove", offsetof(SoulScoreboard, objective_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_remove},
    {5, "objective_display", offsetof(SoulScoreboard, objective_display), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_display},
    {5, "score", offsetof(SoulScoreboard, score), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score},
    {5, "score_set", offsetof(SoulScoreboard, score_set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_set},
    {5, "score_reset", offsetof(SoulScoreboard, score_reset), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_reset},
    {5, "team_add", offsetof(SoulScoreboard, team_add), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_add},
    {5, "team_remove", offsetof(SoulScoreboard, team_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_remove},
    {5, "team_join", offsetof(SoulScoreboard, team_join), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_join},
    {5, "team_leave", offsetof(SoulScoreboard, team_leave), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_leave},
    {5, "team_set", offsetof(SoulScoreboard, team_set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_set},
    {5, "team_of", offsetof(SoulScoreboard, team_of), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Scoreboard_team_of},
    {5, "teams", offsetof(SoulScoreboard, teams), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Scoreboard_teams},
    {5, "team", offsetof(SoulScoreboard, team), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Scoreboard_team},
    {5, "objectives", offsetof(SoulScoreboard, objectives), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Scoreboard_objectives},
    {5, "objective_set", offsetof(SoulScoreboard, objective_set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_set},
    {5, "objective_set_format", offsetof(SoulScoreboard, objective_set_format), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_set_format},
    {5, "scores", offsetof(SoulScoreboard, scores), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Scoreboard_scores},
    {5, "holders", offsetof(SoulScoreboard, holders), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Scoreboard_holders},
    {5, "score_set_locked", offsetof(SoulScoreboard, score_set_locked), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_set_locked},
    {5, "score_set_display", offsetof(SoulScoreboard, score_set_display), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_set_display},
    {5, "score_set_format", offsetof(SoulScoreboard, score_set_format), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_set_format},
    {6, "create", offsetof(SoulBossBars, create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_create},
    {6, "remove", offsetof(SoulBossBars, remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_remove},
    {6, "get", offsetof(SoulBossBars, get), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_get},
    {6, "set", offsetof(SoulBossBars, set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_set},
    {6, "set_name", offsetof(SoulBossBars, set_name), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_set_name},
    {6, "show", offsetof(SoulBossBars, show), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_show},
    {6, "list", offsetof(SoulBossBars, list), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_BossBars_list},
    {6, "info", offsetof(SoulBossBars, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_BossBars_info},
    {6, "entity_bar", offsetof(SoulBossBars, entity_bar), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_BossBars_entity_bar},
    {6, "set_entity_bar", offsetof(SoulBossBars, set_entity_bar), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_BossBars_set_entity_bar},
    {6, "set_entity_bar_name", offsetof(SoulBossBars, set_entity_bar_name), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_BossBars_set_entity_bar_name},
    {6, "show_entity_bar", offsetof(SoulBossBars, show_entity_bar), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_BossBars_show_entity_bar},
    {7, "stats", offsetof(SoulServer, stats), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_stats},
    {7, "set_motd", offsetof(SoulServer, set_motd), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_set_motd},
    {7, "broadcast", offsetof(SoulServer, broadcast), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_broadcast},
    {7, "access_set", offsetof(SoulServer, access_set), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_access_set},
    {7, "access_get", offsetof(SoulServer, access_get), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_access_get},
    {7, "access_list", offsetof(SoulServer, access_list), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Server_access_list},
    {7, "tick_state", offsetof(SoulServer, tick_state), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_tick_state},
    {7, "set_pause_allowed", offsetof(SoulServer, set_pause_allowed), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_pause_allowed},
    {7, "save_players", offsetof(SoulServer, save_players), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_save_players},
    {7, "whitelist_enforced", offsetof(SoulServer, whitelist_enforced), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_whitelist_enforced},
    {7, "set_whitelist_enforced", offsetof(SoulServer, set_whitelist_enforced), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_whitelist_enforced},
    {7, "spawn_protection", offsetof(SoulServer, spawn_protection), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_spawn_protection},
    {7, "set_spawn_protection", offsetof(SoulServer, set_spawn_protection), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_spawn_protection},
    {7, "respawn_world", offsetof(SoulServer, respawn_world), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_respawn_world},
    {7, "maintenance", offsetof(SoulServer, maintenance), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Server_maintenance},
    {7, "set_maintenance", offsetof(SoulServer, set_maintenance), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_set_maintenance},
    {7, "schedule_restart", offsetof(SoulServer, schedule_restart), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_schedule_restart},
    {7, "cancel_restart", offsetof(SoulServer, cancel_restart), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Server_cancel_restart},
    {7, "start_backup", offsetof(SoulServer, start_backup), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Server_start_backup},
    {7, "start_pregen", offsetof(SoulServer, start_pregen), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Server_start_pregen},
    {7, "cancel_pregen", offsetof(SoulServer, cancel_pregen), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Server_cancel_pregen},
    {7, "tick_times", offsetof(SoulServer, tick_times), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Server_tick_times},
    {7, "set_max_players", offsetof(SoulServer, set_max_players), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_max_players},
    {7, "set_pause_when_empty", offsetof(SoulServer, set_pause_when_empty), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_pause_when_empty},
    {7, "set_respawn_world", offsetof(SoulServer, set_respawn_world), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Server_set_respawn_world},
    {7, "update_resources", offsetof(SoulServer, update_resources), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_update_resources},
    {7, "next_entity_id", offsetof(SoulServer, next_entity_id), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_next_entity_id},
    {7, "frozen_ticks_to_run", offsetof(SoulServer, frozen_ticks_to_run), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_frozen_ticks_to_run},
    {7, "ban_entries", offsetof(SoulServer, ban_entries), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Server_ban_entries},
    {7, "idle_timeout", offsetof(SoulServer, idle_timeout), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_idle_timeout},
    {7, "default_game_mode", offsetof(SoulServer, default_game_mode), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_default_game_mode},
    {7, "request_sprint", offsetof(SoulServer, request_sprint), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_request_sprint},
    {7, "save_players_now", offsetof(SoulServer, save_players_now), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Server_save_players_now},
    {7, "tick_window", offsetof(SoulServer, tick_window), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_tick_window},
    {7, "version", offsetof(SoulServer, version), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Server_version},
    {7, "motd", offsetof(SoulServer, motd), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Server_motd},
    {7, "resources", offsetof(SoulServer, resources), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_resources},
    {8, "location", offsetof(SoulEntities, location), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_location},
    {8, "kind", offsetof(SoulEntities, kind), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_kind},
    {8, "teleport", offsetof(SoulEntities, teleport), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_teleport},
    {8, "set_velocity", offsetof(SoulEntities, set_velocity), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_set_velocity},
    {8, "spawn", offsetof(SoulEntities, spawn), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Entities_spawn},
    {8, "remove", offsetof(SoulEntities, remove), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_remove},
    {8, "near", offsetof(SoulEntities, near), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Entities_near},
    {8, "in_box", offsetof(SoulEntities, in_box), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Entities_in_box},
    {8, "get", offsetof(SoulEntities, get), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_get},
    {8, "set", offsetof(SoulEntities, set), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_set},
    {8, "name", offsetof(SoulEntities, name), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Entities_name},
    {8, "set_name", offsetof(SoulEntities, set_name), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_set_name},
    {8, "passengers", offsetof(SoulEntities, passengers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Entities_passengers},
    {8, "vehicle", offsetof(SoulEntities, vehicle), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_vehicle},
    {8, "mount", offsetof(SoulEntities, mount), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_mount},
    {8, "dismount", offsetof(SoulEntities, dismount), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_dismount},
    {8, "attribute", offsetof(SoulEntities, attribute), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_attribute},
    {8, "set_attribute_base", offsetof(SoulEntities, set_attribute_base), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_set_attribute_base},
    {8, "modifiers", offsetof(SoulEntities, modifiers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Entities_modifiers},
    {8, "add_modifier", offsetof(SoulEntities, add_modifier), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_add_modifier},
    {8, "remove_modifier", offsetof(SoulEntities, remove_modifier), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_remove_modifier},
    {8, "add_effect", offsetof(SoulEntities, add_effect), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_add_effect},
    {8, "remove_effect", offsetof(SoulEntities, remove_effect), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_remove_effect},
    {8, "nbt", offsetof(SoulEntities, nbt), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Entities_nbt},
    {8, "merge_nbt", offsetof(SoulEntities, merge_nbt), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_merge_nbt},
    {8, "data", offsetof(SoulEntities, data), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Entities_data},
    {8, "set_data", offsetof(SoulEntities, set_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_set_data},
    {8, "remove_data", offsetof(SoulEntities, remove_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_remove_data},
    {8, "data_keys", offsetof(SoulEntities, data_keys), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Entities_data_keys},
    {8, "viewers", offsetof(SoulEntities, viewers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Entities_viewers},
    {8, "register_attribute", offsetof(SoulEntities, register_attribute), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_register_attribute},
    {8, "act", offsetof(SoulEntities, act), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_act},
    {8, "damage", offsetof(SoulEntities, damage), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_damage},
    {8, "act_text", offsetof(SoulEntities, act_text), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Entities_act_text},
    {8, "touch_attribute", offsetof(SoulEntities, touch_attribute), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_touch_attribute},
    {8, "velocity", offsetof(SoulEntities, velocity), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_velocity},
    {8, "get_many", offsetof(SoulEntities, get_many), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_get_many},
    {8, "nbt_bytes", offsetof(SoulEntities, nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_BYTES_OUT, conf_call_Entities_nbt_bytes},
    {8, "merge_nbt_bytes", offsetof(SoulEntities, merge_nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_merge_nbt_bytes},
    {8, "drop_slot", offsetof(SoulEntities, drop_slot), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Entities_drop_slot},
    {8, "prepare_mob", offsetof(SoulEntities, prepare_mob), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Entities_prepare_mob},
    {8, "spawn_prepared", offsetof(SoulEntities, spawn_prepared), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Entities_spawn_prepared},
    {8, "discard_prepared", offsetof(SoulEntities, discard_prepared), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_discard_prepared},
    {8, "prepared_property", offsetof(SoulEntities, prepared_property), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_prepared_property},
    {8, "set_prepared_property", offsetof(SoulEntities, set_prepared_property), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_set_prepared_property},
    {8, "prepared_attribute", offsetof(SoulEntities, prepared_attribute), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_prepared_attribute},
    {8, "set_prepared_base", offsetof(SoulEntities, set_prepared_base), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_set_prepared_base},
    {8, "prepared_slot", offsetof(SoulEntities, prepared_slot), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_prepared_slot},
    {8, "set_prepared_slot", offsetof(SoulEntities, set_prepared_slot), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Entities_set_prepared_slot},
    {8, "prepared_data", offsetof(SoulEntities, prepared_data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Entities_prepared_data},
    {8, "in_box_into", offsetof(SoulEntities, in_box_into), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Entities_in_box_into},
    {8, "all_into", offsetof(SoulEntities, all_into), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Entities_all_into},
    {8, "watch_removal", offsetof(SoulEntities, watch_removal), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Entities_watch_removal},
    {8, "teleport_with", offsetof(SoulEntities, teleport_with), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_teleport_with},
    {8, "move_now", offsetof(SoulEntities, move_now), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Entities_move_now},
    {8, "load_nbt_bytes", offsetof(SoulEntities, load_nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_load_nbt_bytes},
    {9, "target", offsetof(SoulAi, target), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Ai_target},
    {9, "set_target", offsetof(SoulAi, set_target), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_set_target},
    {9, "navigate", offsetof(SoulAi, navigate), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_navigate},
    {9, "move_to", offsetof(SoulAi, move_to), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_move_to},
    {9, "attack", offsetof(SoulAi, attack), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_attack},
    {9, "add_goal", offsetof(SoulAi, add_goal), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_add_goal},
    {9, "remove_goal", offsetof(SoulAi, remove_goal), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_remove_goal},
    {9, "clear_goals", offsetof(SoulAi, clear_goals), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_clear_goals},
    {9, "spawn_npc", offsetof(SoulAi, spawn_npc), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Ai_spawn_npc},
    {9, "set_npc_profile", offsetof(SoulAi, set_npc_profile), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Ai_set_npc_profile},
    {9, "add_context_goal", offsetof(SoulAi, add_context_goal), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_add_context_goal},
    {9, "goals", offsetof(SoulAi, goals), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Ai_goals},
    {9, "remove_vanilla_goals", offsetof(SoulAi, remove_vanilla_goals), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_remove_vanilla_goals},
    {9, "find_path", offsetof(SoulAi, find_path), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Ai_find_path},
    {9, "path", offsetof(SoulAi, path), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Ai_path},
    {9, "nav_flags", offsetof(SoulAi, nav_flags), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Ai_nav_flags},
    {9, "set_nav_flags", offsetof(SoulAi, set_nav_flags), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_set_nav_flags},
    {9, "look_at", offsetof(SoulAi, look_at), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_look_at},
    {10, "list", offsetof(SoulWorlds, list), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Worlds_list},
    {10, "info", offsetof(SoulWorlds, info), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Worlds_info},
    {10, "find", offsetof(SoulWorlds, find), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Worlds_find},
    {10, "create", offsetof(SoulWorlds, create), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Worlds_create},
    {10, "open", offsetof(SoulWorlds, open), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Worlds_open},
    {10, "unload", offsetof(SoulWorlds, unload), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_unload},
    {10, "time", offsetof(SoulWorlds, time), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_time},
    {10, "set_time", offsetof(SoulWorlds, set_time), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_set_time},
    {10, "weather", offsetof(SoulWorlds, weather), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_weather},
    {10, "set_weather", offsetof(SoulWorlds, set_weather), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_set_weather},
    {10, "game_rule", offsetof(SoulWorlds, game_rule), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Worlds_game_rule},
    {10, "set_game_rule", offsetof(SoulWorlds, set_game_rule), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Worlds_set_game_rule},
    {10, "spawn", offsetof(SoulWorlds, spawn), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_spawn},
    {10, "set_spawn", offsetof(SoulWorlds, set_spawn), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_spawn},
    {10, "border", offsetof(SoulWorlds, border), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_border},
    {10, "set_border", offsetof(SoulWorlds, set_border), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_border},
    {10, "explode", offsetof(SoulWorlds, explode), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_explode},
    {10, "raytrace", offsetof(SoulWorlds, raytrace), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_raytrace},
    {10, "collision_boxes", offsetof(SoulWorlds, collision_boxes), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Worlds_collision_boxes},
    {10, "box_check", offsetof(SoulWorlds, box_check), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_box_check},
    {10, "collide_move", offsetof(SoulWorlds, collide_move), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_collide_move},
    {10, "strike_lightning", offsetof(SoulWorlds, strike_lightning), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_strike_lightning},
    {10, "game_time", offsetof(SoulWorlds, game_time), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_game_time},
    {10, "sky_darken", offsetof(SoulWorlds, sky_darken), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_sky_darken},
    {10, "view_distance", offsetof(SoulWorlds, view_distance), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_view_distance},
    {10, "set_view_distance", offsetof(SoulWorlds, set_view_distance), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_set_view_distance},
    {10, "simulation_distance", offsetof(SoulWorlds, simulation_distance), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_simulation_distance},
    {10, "set_simulation_distance", offsetof(SoulWorlds, set_simulation_distance), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_set_simulation_distance},
    {10, "place_feature", offsetof(SoulWorlds, place_feature), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Worlds_place_feature},
    {10, "spawn_limit", offsetof(SoulWorlds, spawn_limit), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_spawn_limit},
    {10, "set_spawn_limit", offsetof(SoulWorlds, set_spawn_limit), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_spawn_limit},
    {10, "ticks_per_spawn", offsetof(SoulWorlds, ticks_per_spawn), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_ticks_per_spawn},
    {10, "set_ticks_per_spawn", offsetof(SoulWorlds, set_ticks_per_spawn), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_ticks_per_spawn},
    {10, "spawn_flags", offsetof(SoulWorlds, spawn_flags), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_spawn_flags},
    {10, "set_spawn_flags", offsetof(SoulWorlds, set_spawn_flags), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_spawn_flags},
    {10, "bonus_chest", offsetof(SoulWorlds, bonus_chest), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_bonus_chest},
    {10, "game_event", offsetof(SoulWorlds, game_event), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_game_event},
    {10, "locate_structure", offsetof(SoulWorlds, locate_structure), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_locate_structure},
    {10, "dragon_fight", offsetof(SoulWorlds, dragon_fight), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_dragon_fight},
    {10, "dragon_fight_act", offsetof(SoulWorlds, dragon_fight_act), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_dragon_fight_act},
    {10, "locate_biome", offsetof(SoulWorlds, locate_biome), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_locate_biome},
    {10, "prop", offsetof(SoulWorlds, prop), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_prop},
    {10, "set_prop", offsetof(SoulWorlds, set_prop), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_prop},
    {10, "lightning_target", offsetof(SoulWorlds, lightning_target), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_lightning_target},
    {10, "plugin_data", offsetof(SoulWorlds, plugin_data), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_BYTES_OUT | CONF_F_SUBJECT_WORLD, conf_call_Worlds_plugin_data},
    {10, "set_plugin_data", offsetof(SoulWorlds, set_plugin_data), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_plugin_data},
    {10, "respawn_position", offsetof(SoulWorlds, respawn_position), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_respawn_position},
    {10, "poi", offsetof(SoulWorlds, poi), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Worlds_poi},
    {10, "clock", offsetof(SoulWorlds, clock), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_clock},
    {10, "set_clock", offsetof(SoulWorlds, set_clock), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_clock},
    {10, "structure_at", offsetof(SoulWorlds, structure_at), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_structure_at},
    {10, "particles", offsetof(SoulWorlds, particles), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_particles},
    {10, "play_sound", offsetof(SoulWorlds, play_sound), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_play_sound},
    {10, "plan_feature", offsetof(SoulWorlds, plan_feature), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Worlds_plan_feature},
    {10, "save_now", offsetof(SoulWorlds, save_now), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX | CONF_F_WORLD_IN, conf_call_Worlds_save_now},
    {10, "unload_now", offsetof(SoulWorlds, unload_now), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX | CONF_F_WORLD_IN, conf_call_Worlds_unload_now},
    {11, "parse_state", offsetof(SoulBlocks, parse_state), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Blocks_parse_state},
    {11, "state_text", offsetof(SoulBlocks, state_text), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Blocks_state_text},
    {11, "state_type", offsetof(SoulBlocks, state_type), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Blocks_state_type},
    {11, "get", offsetof(SoulBlocks, get), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_get},
    {11, "set", offsetof(SoulBlocks, set), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set},
    {11, "get_box", offsetof(SoulBlocks, get_box), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_get_box},
    {11, "set_box", offsetof(SoulBlocks, set_box), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set_box},
    {11, "entity_nbt", offsetof(SoulBlocks, entity_nbt), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STR_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_entity_nbt},
    {11, "merge_entity_nbt", offsetof(SoulBlocks, merge_entity_nbt), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_merge_entity_nbt},
    {11, "biome", offsetof(SoulBlocks, biome), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_biome},
    {11, "set_biome", offsetof(SoulBlocks, set_biome), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set_biome},
    {11, "light", offsetof(SoulBlocks, light), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_light},
    {11, "destroy", offsetof(SoulBlocks, destroy), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STACK_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_destroy},
    {11, "drops", offsetof(SoulBlocks, drops), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STACK_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_drops},
    {11, "signal", offsetof(SoulBlocks, signal), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_signal},
    {11, "bone_meal", offsetof(SoulBlocks, bone_meal), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_bone_meal},
    {11, "tick_block", offsetof(SoulBlocks, tick_block), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_tick_block},
    {11, "can_survive", offsetof(SoulBlocks, can_survive), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_can_survive},
    {11, "ring_bell", offsetof(SoulBlocks, ring_bell), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_ring_bell},
    {11, "bell", offsetof(SoulBlocks, bell), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_bell},
    {11, "release_bees", offsetof(SoulBlocks, release_bees), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_release_bees},
    {11, "add_bee", offsetof(SoulBlocks, add_bee), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_add_bee},
    {11, "face_sturdy", offsetof(SoulBlocks, face_sturdy), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Blocks_face_sturdy},
    {11, "state_shape", offsetof(SoulBlocks, state_shape), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Blocks_state_shape},
    {11, "dispense", offsetof(SoulBlocks, dispense), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_dispense},
    {11, "stop_jukebox", offsetof(SoulBlocks, stop_jukebox), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_stop_jukebox},
    {11, "destroy_progress", offsetof(SoulBlocks, destroy_progress), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_destroy_progress},
    {11, "is_suffocating", offsetof(SoulBlocks, is_suffocating), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_is_suffocating},
    {11, "prop", offsetof(SoulBlocks, prop), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_prop},
    {11, "set_prop", offsetof(SoulBlocks, set_prop), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set_prop},
    {11, "act", offsetof(SoulBlocks, act), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_act},
    {11, "read_key", offsetof(SoulBlocks, read_key), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_read_key},
    {11, "heights", offsetof(SoulBlocks, heights), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_heights},
    {11, "data", offsetof(SoulBlocks, data), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_data},
    {11, "set_data", offsetof(SoulBlocks, set_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set_data},
    {11, "remove_data", offsetof(SoulBlocks, remove_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_remove_data},
    {11, "data_keys", offsetof(SoulBlocks, data_keys), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_data_keys},
    {11, "entity_nbt_bytes", offsetof(SoulBlocks, entity_nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_BYTES_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_entity_nbt_bytes},
    {11, "merge_entity_nbt_bytes", offsetof(SoulBlocks, merge_entity_nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_merge_entity_nbt_bytes},
    {11, "update_state", offsetof(SoulBlocks, update_state), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_update_state},
    {11, "state_outline", offsetof(SoulBlocks, state_outline), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Blocks_state_outline},
    {12, "state", offsetof(SoulChunks, state), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_state},
    {12, "load", offsetof(SoulChunks, load), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_load},
    {12, "set_force_loaded", offsetof(SoulChunks, set_force_loaded), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_set_force_loaded},
    {12, "set_ticket", offsetof(SoulChunks, set_ticket), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_set_ticket},
    {12, "capture", offsetof(SoulChunks, capture), CONF_TIER_EXTENSION, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_capture},
    {12, "capture_nbt", offsetof(SoulChunks, capture_nbt), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_BYTES_OUT, conf_call_Chunks_capture_nbt},
    {12, "read", offsetof(SoulChunks, read), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_read},
    {12, "write", offsetof(SoulChunks, write), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_write},
    {12, "read_queued", offsetof(SoulChunks, read_queued), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_WORLD_IN, conf_call_Chunks_read_queued},
    {12, "write_queued", offsetof(SoulChunks, write_queued), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_WORLD_IN, conf_call_Chunks_write_queued},
    {12, "request", offsetof(SoulChunks, request), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_WORLD_IN, conf_call_Chunks_request},
    {12, "unload", offsetof(SoulChunks, unload), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_unload},
    {12, "is_force_loaded", offsetof(SoulChunks, is_force_loaded), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_is_force_loaded},
    {12, "force_loaded", offsetof(SoulChunks, force_loaded), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Chunks_force_loaded},
    {12, "refresh", offsetof(SoulChunks, refresh), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_refresh},
    {12, "structures", offsetof(SoulChunks, structures), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Chunks_structures},
    {12, "set_inhabited_time", offsetof(SoulChunks, set_inhabited_time), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_set_inhabited_time},
    {12, "light", offsetof(SoulChunks, light), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_BYTES_OUT | CONF_F_SUBJECT_WORLD, conf_call_Chunks_light},
    {12, "loaded", offsetof(SoulChunks, loaded), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Chunks_loaded},
    {12, "capture_queued", offsetof(SoulChunks, capture_queued), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_WORLD_IN, conf_call_Chunks_capture_queued},
    {12, "release_capture", offsetof(SoulChunks, release_capture), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Chunks_release_capture},
    {13, "create", offsetof(SoulItems, create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Items_create},
    {13, "from_snbt", offsetof(SoulItems, from_snbt), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Items_from_snbt},
    {13, "to_snbt", offsetof(SoulItems, to_snbt), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_STR_OUT, conf_call_Items_to_snbt},
    {13, "from_nbt", offsetof(SoulItems, from_nbt), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Items_from_nbt},
    {13, "to_nbt", offsetof(SoulItems, to_nbt), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_BYTES_OUT, conf_call_Items_to_nbt},
    {13, "copy", offsetof(SoulItems, copy), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_copy},
    {13, "release", offsetof(SoulItems, release), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_release},
    {13, "kind", offsetof(SoulItems, kind), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_kind},
    {13, "count", offsetof(SoulItems, count), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_count},
    {13, "set_count", offsetof(SoulItems, set_count), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_set_count},
    {13, "same", offsetof(SoulItems, same), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_same},
    {13, "component", offsetof(SoulItems, component), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN | CONF_F_STR_OUT, conf_call_Items_component},
    {13, "set_component", offsetof(SoulItems, set_component), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Items_set_component},
    {13, "data", offsetof(SoulItems, data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN | CONF_F_LIST_OUT, conf_call_Items_data},
    {13, "set_data", offsetof(SoulItems, set_data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Items_set_data},
    {13, "remove_data", offsetof(SoulItems, remove_data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Items_remove_data},
    {13, "data_keys", offsetof(SoulItems, data_keys), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_LIST_OUT, conf_call_Items_data_keys},
    {13, "enchant_with_levels", offsetof(SoulItems, enchant_with_levels), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_enchant_with_levels},
    {13, "damage_item", offsetof(SoulItems, damage_item), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_damage_item},
    {13, "fuel_ticks", offsetof(SoulItems, fuel_ticks), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_fuel_ticks},
    {13, "components", offsetof(SoulItems, components), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_BYTES_OUT, conf_call_Items_components},
    {13, "set_components", offsetof(SoulItems, set_components), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_set_components},
    {13, "reset_component", offsetof(SoulItems, reset_component), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Items_reset_component},
    {13, "wire_len", offsetof(SoulItems, wire_len), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Items_wire_len},
    {13, "from_wire", offsetof(SoulItems, from_wire), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Items_from_wire},
    {13, "to_wire", offsetof(SoulItems, to_wire), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_BYTES_OUT, conf_call_Items_to_wire},
    {14, "slot", offsetof(SoulInventories, slot), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_slot},
    {14, "set_slot", offsetof(SoulInventories, set_slot), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Inventories_set_slot},
    {14, "give", offsetof(SoulInventories, give), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Inventories_give},
    {14, "open_menu", offsetof(SoulInventories, open_menu), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_open_menu},
    {14, "menu_slot", offsetof(SoulInventories, menu_slot), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_menu_slot},
    {14, "set_menu_slot", offsetof(SoulInventories, set_menu_slot), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Inventories_set_menu_slot},
    {14, "close_menu", offsetof(SoulInventories, close_menu), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_close_menu},
    {14, "create_container", offsetof(SoulInventories, create_container), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Inventories_create_container},
    {14, "release_container", offsetof(SoulInventories, release_container), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Inventories_release_container},
    {14, "container_slot", offsetof(SoulInventories, container_slot), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Inventories_container_slot},
    {14, "set_container_slot", offsetof(SoulInventories, set_container_slot), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Inventories_set_container_slot},
    {14, "container_version", offsetof(SoulInventories, container_version), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Inventories_container_version},
    {14, "set_menu_title", offsetof(SoulInventories, set_menu_title), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_set_menu_title},
    {14, "menu_cursor", offsetof(SoulInventories, menu_cursor), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_menu_cursor},
    {14, "set_menu_cursor", offsetof(SoulInventories, set_menu_cursor), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Inventories_set_menu_cursor},
    {14, "menu_data", offsetof(SoulInventories, menu_data), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_menu_data},
    {14, "set_menu_data", offsetof(SoulInventories, set_menu_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_menu_data},
    {14, "anvil_text", offsetof(SoulInventories, anvil_text), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Inventories_anvil_text},
    {14, "anvil", offsetof(SoulInventories, anvil), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_anvil},
    {14, "set_anvil", offsetof(SoulInventories, set_anvil), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_anvil},
    {14, "menu_recipe", offsetof(SoulInventories, menu_recipe), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_menu_recipe},
    {14, "merchant", offsetof(SoulInventories, merchant), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_merchant},
    {14, "menu_offers", offsetof(SoulInventories, menu_offers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Inventories_menu_offers},
    {14, "broadcast_changes", offsetof(SoulInventories, broadcast_changes), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_broadcast_changes},
    {14, "move_slot", offsetof(SoulInventories, move_slot), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_move_slot},
    {14, "swap_slots", offsetof(SoulInventories, swap_slots), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_swap_slots},
    {14, "take_into", offsetof(SoulInventories, take_into), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_take_into},
    {14, "holder_size", offsetof(SoulInventories, holder_size), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_holder_size},
    {14, "slots", offsetof(SoulInventories, slots), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_slots},
    {14, "set_slots", offsetof(SoulInventories, set_slots), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_slots},
    {14, "offers", offsetof(SoulInventories, offers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Inventories_offers},
    {14, "set_offers", offsetof(SoulInventories, set_offers), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_offers},
    {14, "holder_max_stack", offsetof(SoulInventories, holder_max_stack), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_holder_max_stack},
    {14, "set_holder_max_stack", offsetof(SoulInventories, set_holder_max_stack), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_holder_max_stack},
    {14, "slot_contents", offsetof(SoulInventories, slot_contents), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_slot_contents},
    {14, "set_slot_contents", offsetof(SoulInventories, set_slot_contents), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_slot_contents},
    {14, "player_stamps", offsetof(SoulInventories, player_stamps), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_player_stamps},
    {15, "identity", offsetof(SoulMenuTargets, identity), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_MenuTargets_identity},
    {15, "open_target", offsetof(SoulMenuTargets, open_target), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_MenuTargets_open_target},
    {15, "close_target", offsetof(SoulMenuTargets, close_target), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_MenuTargets_close_target},
    {15, "open_remote", offsetof(SoulMenuTargets, open_remote), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_CTX | CONF_F_STR_IN, conf_call_MenuTargets_open_remote},
    {15, "close_remote", offsetof(SoulMenuTargets, close_remote), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_CTX, conf_call_MenuTargets_close_remote},
    {15, "prepare_target", offsetof(SoulMenuTargets, prepare_target), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_MenuTargets_prepare_target},
    {15, "unlocks", offsetof(SoulMenuTargets, unlocks), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STACK_IN | CONF_F_SUBJECT_WORLD, conf_call_MenuTargets_unlocks},
    {16, "track", offsetof(SoulMenuStorage, track), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_MenuStorage_track},
    {16, "deposits", offsetof(SoulMenuStorage, deposits), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_MenuStorage_deposits},
    {16, "attach", offsetof(SoulMenuStorage, attach), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_MenuStorage_attach},
    {16, "restore", offsetof(SoulMenuStorage, restore), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_MenuStorage_restore},
    {16, "restore_saved", offsetof(SoulMenuStorage, restore_saved), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_MenuStorage_restore_saved},
    {17, "list", offsetof(SoulRecipes, list), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Recipes_list},
    {17, "info", offsetof(SoulRecipes, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Recipes_info},
    {17, "add", offsetof(SoulRecipes, add), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Recipes_add},
    {17, "remove", offsetof(SoulRecipes, remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Recipes_remove},
    {17, "discover", offsetof(SoulRecipes, discover), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Recipes_discover},
    {17, "discovered", offsetof(SoulRecipes, discovered), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Recipes_discovered},
    {17, "clear", offsetof(SoulRecipes, clear), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Recipes_clear},
    {17, "craft", offsetof(SoulRecipes, craft), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Recipes_craft},
    {17, "craft_recipe", offsetof(SoulRecipes, craft_recipe), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STR_OUT | CONF_F_SUBJECT_WORLD, conf_call_Recipes_craft_recipe},
    {18, "list", offsetof(SoulAdvancements, list), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Advancements_list},
    {18, "info", offsetof(SoulAdvancements, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Advancements_info},
    {18, "progress", offsetof(SoulAdvancements, progress), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Advancements_progress},
    {18, "load", offsetof(SoulAdvancements, load), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Advancements_load},
    {18, "remove", offsetof(SoulAdvancements, remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Advancements_remove},
    {18, "toast", offsetof(SoulAdvancements, toast), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Advancements_toast},
    {19, "schedule", offsetof(SoulScheduler, schedule), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Scheduler_schedule},
    {19, "cancel", offsetof(SoulScheduler, cancel), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Scheduler_cancel},
    {19, "current", offsetof(SoulScheduler, current), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Scheduler_current},
    {19, "of_entity", offsetof(SoulScheduler, of_entity), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Scheduler_of_entity},
    {19, "thread_ctx", offsetof(SoulScheduler, thread_ctx), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Scheduler_thread_ctx},
    {20, "subscribe", offsetof(SoulNetwork, subscribe), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_subscribe},
    {20, "unsubscribe", offsetof(SoulNetwork, unsubscribe), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_unsubscribe},
    {20, "packet_id", offsetof(SoulNetwork, packet_id), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Network_packet_id},
    {20, "packet_name", offsetof(SoulNetwork, packet_name), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_OUT, conf_call_Network_packet_name},
    {20, "protocol_version", offsetof(SoulNetwork, protocol_version), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_protocol_version},
    {20, "send", offsetof(SoulNetwork, send), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_send},
    {20, "receive", offsetof(SoulNetwork, receive), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_receive},
    {20, "register_channel", offsetof(SoulNetwork, register_channel), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Network_register_channel},
    {20, "send_plugin_message", offsetof(SoulNetwork, send_plugin_message), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Network_send_plugin_message},
    {20, "subscribe_transactions", offsetof(SoulNetwork, subscribe_transactions), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_subscribe_transactions},
    {20, "unsubscribe_transactions", offsetof(SoulNetwork, unsubscribe_transactions), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_unsubscribe_transactions},
    {20, "send_transaction", offsetof(SoulNetwork, send_transaction), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_send_transaction},
    {20, "send_connection", offsetof(SoulNetwork, send_connection), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_send_connection},
    {20, "receive_connection", offsetof(SoulNetwork, receive_connection), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_receive_connection},
    {20, "hold_configuration", offsetof(SoulNetwork, hold_configuration), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_hold_configuration},
    {20, "release_configuration", offsetof(SoulNetwork, release_configuration), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_release_configuration},
    {20, "reconfigure", offsetof(SoulNetwork, reconfigure), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_reconfigure},
    {20, "set_login_profile", offsetof(SoulNetwork, set_login_profile), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Network_set_login_profile},
    {20, "decode", offsetof(SoulNetwork, decode), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_BYTES_OUT, conf_call_Network_decode},
    {20, "encode", offsetof(SoulNetwork, encode), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_BYTES_OUT, conf_call_Network_encode},
    {20, "subscribe_http", offsetof(SoulNetwork, subscribe_http), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_subscribe_http},
    {20, "unsubscribe_http", offsetof(SoulNetwork, unsubscribe_http), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_unsubscribe_http},
    {20, "http_write", offsetof(SoulNetwork, http_write), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_http_write},
    {20, "http_close", offsetof(SoulNetwork, http_close), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_http_close},
    {21, "generator", offsetof(SoulSlots, generator), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_generator},
    {21, "populator", offsetof(SoulSlots, populator), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_populator},
    {21, "permissions", offsetof(SoulSlots, permissions), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_permissions},
    {21, "player_data", offsetof(SoulSlots, player_data), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_player_data},
    {21, "permissions_with_location", offsetof(SoulSlots, permissions_with_location), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_permissions_with_location},
    {21, "mark_post_processing", offsetof(SoulSlots, mark_post_processing), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_mark_post_processing},
    {21, "density_function", offsetof(SoulSlots, density_function), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_density_function},
    {22, "set_hosted", offsetof(SoulHosting, set_hosted), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_set_hosted},
    {22, "vanilla_server_jar", offsetof(SoulHosting, vanilla_server_jar), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_STR_OUT, conf_call_Hosting_vanilla_server_jar},
    {22, "reserve_entity_ids", offsetof(SoulHosting, reserve_entity_ids), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Hosting_reserve_entity_ids},
    {22, "add_child", offsetof(SoulHosting, add_child), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_add_child},
    {22, "remove_child", offsetof(SoulHosting, remove_child), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_remove_child},
    {22, "set_child_state", offsetof(SoulHosting, set_child_state), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_set_child_state},
    {22, "set_hang_report", offsetof(SoulHosting, set_hang_report), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_set_hang_report},
    {23, "player", offsetof(SoulBedrock, player), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Bedrock_player},
    {23, "send_form", offsetof(SoulBedrock, send_form), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Bedrock_send_form},
    {24, "roll", offsetof(SoulLoot, roll), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Loot_roll},
    {25, "list", offsetof(SoulRaids, list), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Raids_list},
    {25, "raiders", offsetof(SoulRaids, raiders), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Raids_raiders},
    {25, "heroes", offsetof(SoulRaids, heroes), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Raids_heroes},
    {25, "set_bad_omen", offsetof(SoulRaids, set_bad_omen), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Raids_set_bad_omen},
    {26, "info", offsetof(SoulMaps, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_info},
    {26, "set_info", offsetof(SoulMaps, set_info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_set_info},
    {26, "create", offsetof(SoulMaps, create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_create},
    {26, "colors", offsetof(SoulMaps, colors), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_colors},
    {26, "holders", offsetof(SoulMaps, holders), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Maps_holders},
    {26, "set_plugin_drawn", offsetof(SoulMaps, set_plugin_drawn), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_set_plugin_drawn},
    {27, "transform", offsetof(SoulWorldgen, transform), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Worldgen_transform},
    {28, "bar_create", offsetof(SoulClient, bar_create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_bar_create},
    {28, "bar_set", offsetof(SoulClient, bar_set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_bar_set},
    {28, "bar_show", offsetof(SoulClient, bar_show), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_bar_show},
    {28, "bar_release", offsetof(SoulClient, bar_release), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_bar_release},
    {28, "board_create", offsetof(SoulClient, board_create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_create},
    {28, "board_objective", offsetof(SoulClient, board_objective), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_objective},
    {28, "board_objective_remove", offsetof(SoulClient, board_objective_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_objective_remove},
    {28, "board_display", offsetof(SoulClient, board_display), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_display},
    {28, "board_score", offsetof(SoulClient, board_score), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_score},
    {28, "board_score_reset", offsetof(SoulClient, board_score_reset), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_score_reset},
    {28, "board_team", offsetof(SoulClient, board_team), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_team},
    {28, "board_team_remove", offsetof(SoulClient, board_team_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_team_remove},
    {28, "board_team_members", offsetof(SoulClient, board_team_members), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_team_members},
    {28, "board_show", offsetof(SoulClient, board_show), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_show},
    {28, "board_release", offsetof(SoulClient, board_release), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_release},
    {28, "set_border", offsetof(SoulClient, set_border), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_set_border},
    {28, "animate", offsetof(SoulClient, animate), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_animate},
    {28, "block_damage", offsetof(SoulClient, block_damage), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Client_block_damage},
    {28, "level_event", offsetof(SoulClient, level_event), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Client_level_event},
    {28, "show_health", offsetof(SoulClient, show_health), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_health},
    {28, "show_experience", offsetof(SoulClient, show_experience), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_experience},
    {28, "show_effect", offsetof(SoulClient, show_effect), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_effect},
    {28, "hide_effect", offsetof(SoulClient, hide_effect), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_hide_effect},
    {28, "camera", offsetof(SoulClient, camera), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_camera},
    {28, "clear_title", offsetof(SoulClient, clear_title), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_clear_title},
    {28, "show_screen", offsetof(SoulClient, show_screen), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_screen},
    {28, "look_at", offsetof(SoulClient, look_at), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_look_at},
    {28, "show_op_level", offsetof(SoulClient, show_op_level), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_op_level},
    {28, "show_block_entity", offsetof(SoulClient, show_block_entity), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_block_entity},
    {28, "fake_spawn", offsetof(SoulClient, fake_spawn), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_spawn},
    {28, "fake_move", offsetof(SoulClient, fake_move), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_move},
    {28, "fake_data", offsetof(SoulClient, fake_data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_data},
    {28, "fake_equipment", offsetof(SoulClient, fake_equipment), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_equipment},
    {28, "fake_show", offsetof(SoulClient, fake_show), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_show},
    {28, "fake_remove", offsetof(SoulClient, fake_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_remove},
    {28, "tab_entry", offsetof(SoulClient, tab_entry), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_tab_entry},
    {28, "tab_remove", offsetof(SoulClient, tab_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_tab_remove},
    {28, "tab_listed", offsetof(SoulClient, tab_listed), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_tab_listed},
    {28, "map_update", offsetof(SoulClient, map_update), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_map_update},
    {28, "store_cookie", offsetof(SoulClient, store_cookie), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_store_cookie},
    {28, "server_links", offsetof(SoulClient, server_links), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_server_links},
    {28, "chat_completions", offsetof(SoulClient, chat_completions), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_chat_completions},
    {28, "request_cookie", offsetof(SoulClient, request_cookie), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_request_cookie},
    {28, "entity_view", offsetof(SoulClient, entity_view), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_entity_view},
    {29, "load", offsetof(SoulStructures, load), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Structures_load},
    {29, "save", offsetof(SoulStructures, save), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_BYTES_OUT, conf_call_Structures_save},
    {29, "find", offsetof(SoulStructures, find), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Structures_find},
    {29, "capture", offsetof(SoulStructures, capture), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Structures_capture},
    {29, "place", offsetof(SoulStructures, place), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Structures_place},
    {29, "info", offsetof(SoulStructures, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Structures_info},
    {29, "release", offsetof(SoulStructures, release), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Structures_release},
    {29, "store", offsetof(SoulStructures, store), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Structures_store},
    {29, "forget", offsetof(SoulStructures, forget), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Structures_forget},
    {30, "world", offsetof(SoulTrim, world), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Trim_world},
    {30, "generator", offsetof(SoulTrim, generator), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Trim_generator},
    {30, "dimension", offsetof(SoulTrim, dimension), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Trim_dimension},
    {30, "regions", offsetof(SoulTrim, regions), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Trim_regions},
    {30, "scan_region", offsetof(SoulTrim, scan_region), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Trim_scan_region},
    {30, "places", offsetof(SoulTrim, places), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Trim_places},
    {30, "poi_places", offsetof(SoulTrim, poi_places), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Trim_poi_places},
    {30, "run_create", offsetof(SoulTrim, run_create), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Trim_run_create},
    {30, "runs", offsetof(SoulTrim, runs), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Trim_runs},
    {30, "run_info", offsetof(SoulTrim, run_info), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_run_info},
    {30, "run_read", offsetof(SoulTrim, run_read), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_BYTES_OUT, conf_call_Trim_run_read},
    {30, "run_write", offsetof(SoulTrim, run_write), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_run_write},
    {30, "run_remove", offsetof(SoulTrim, run_remove), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_run_remove},
    {30, "remove", offsetof(SoulTrim, remove), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_remove},
    {30, "undo_files", offsetof(SoulTrim, undo_files), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_undo_files},
    {30, "restore", offsetof(SoulTrim, restore), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_restore},
    {30, "backup", offsetof(SoulTrim, backup), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Trim_backup},
    {30, "busy", offsetof(SoulTrim, busy), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Trim_busy},
    {31, "placeholder_register", offsetof(SoulServices, placeholder_register), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_placeholder_register},
    {31, "placeholder_unregister", offsetof(SoulServices, placeholder_unregister), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Services_placeholder_unregister},
    {31, "placeholder_resolve", offsetof(SoulServices, placeholder_resolve), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Services_placeholder_resolve},
    {31, "placeholder_value", offsetof(SoulServices, placeholder_value), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Services_placeholder_value},
    {31, "economy_register", offsetof(SoulServices, economy_register), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_economy_register},
    {31, "economy_unregister", offsetof(SoulServices, economy_unregister), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_economy_unregister},
    {31, "economy_has_account", offsetof(SoulServices, economy_has_account), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_economy_has_account},
    {31, "economy_create_account", offsetof(SoulServices, economy_create_account), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_economy_create_account},
    {31, "economy_balance", offsetof(SoulServices, economy_balance), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Services_economy_balance},
    {31, "economy_change", offsetof(SoulServices, economy_change), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Services_economy_change},
    {31, "economy_text", offsetof(SoulServices, economy_text), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Services_economy_text},
    {31, "economy_digits", offsetof(SoulServices, economy_digits), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_economy_digits},
    {31, "groups_register", offsetof(SoulServices, groups_register), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_groups_register},
    {31, "groups_unregister", offsetof(SoulServices, groups_unregister), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_groups_unregister},
    {31, "groups_list", offsetof(SoulServices, groups_list), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Services_groups_list},
    {31, "groups_value", offsetof(SoulServices, groups_value), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Services_groups_value},
    {31, "groups_listen", offsetof(SoulServices, groups_listen), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_groups_listen},
    {31, "groups_changed", offsetof(SoulServices, groups_changed), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Services_groups_changed},
    {31, "protection_register", offsetof(SoulServices, protection_register), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_protection_register},
    {31, "protection_unregister", offsetof(SoulServices, protection_unregister), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_protection_unregister},
    {31, "may", offsetof(SoulServices, may), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Services_may},
    {31, "providers", offsetof(SoulServices, providers), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_LIST_OUT, conf_call_Services_providers},
    {32, "provider_register", offsetof(SoulAudio, provider_register), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_provider_register},
    {32, "provider_unregister", offsetof(SoulAudio, provider_unregister), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_provider_unregister},
    {32, "distance", offsetof(SoulAudio, distance), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_distance},
    {32, "open", offsetof(SoulAudio, open), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_open},
    {32, "update", offsetof(SoulAudio, update), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_update},
    {32, "target", offsetof(SoulAudio, target), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_target},
    {32, "frame", offsetof(SoulAudio, frame), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_frame},
    {32, "close", offsetof(SoulAudio, close), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_close},
    {32, "codec_open", offsetof(SoulAudio, codec_open), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_codec_open},
    {32, "codec", offsetof(SoulAudio, codec), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_BYTES_OUT, conf_call_Audio_codec},
    {32, "category", offsetof(SoulAudio, category), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_category},
    {32, "category_remove", offsetof(SoulAudio, category_remove), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Audio_category_remove},
    {32, "voice_state", offsetof(SoulAudio, voice_state), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Audio_voice_state},
    {33, "place", offsetof(SoulFakePlayers, place), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_CTX, conf_call_FakePlayers_place},
    {33, "remove", offsetof(SoulFakePlayers, remove), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_CTX, conf_call_FakePlayers_remove},
    {33, "take_packet", offsetof(SoulFakePlayers, take_packet), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_CTX | CONF_F_BYTES_OUT, conf_call_FakePlayers_take_packet},
    {34, "add", offsetof(SoulTranslations, add), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Translations_add},
    {34, "set_default_locale", offsetof(SoulTranslations, set_default_locale), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Translations_set_default_locale},
    {34, "clear", offsetof(SoulTranslations, clear), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Translations_clear},
    {34, "pattern", offsetof(SoulTranslations, pattern), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Translations_pattern},
};
