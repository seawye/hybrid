/* The host conformance cases of the Hybrid plugin ABI 1.3, generated from
 * hybrid-abi. Do not edit. Included by conformance.c, which defines the conf_* helpers. */
/* SPDX-License-Identifier: Apache-2.0 */

/* Callbacks the plugin hands to the host. */
static HybridStatus conf_cb_CommandFn(void *user, HybridContext *ctx, const HybridCommandInvocation *invocation, int32_t *result) {
    (void)ctx;
    (void)invocation;
    (void)result;
    conf_callback(user, "CommandFn");
    return HYBRID_STATUS_OK;
}
static HybridBool conf_cb_ContextGoalCheckFn(void *user, HybridContext *ctx, const HybridGoalMob *mob) {
    (void)ctx;
    (void)mob;
    conf_callback(user, "ContextGoalCheckFn");
    return 0;
}
static void conf_cb_ContextGoalFn(void *user, HybridContext *ctx, const HybridGoalMob *mob) {
    (void)ctx;
    (void)mob;
    conf_callback(user, "ContextGoalFn");
}
static void conf_cb_ContextGoalTickFn(void *user, HybridContext *ctx, const HybridGoalMob *mob, HybridGoalAction *action) {
    (void)ctx;
    (void)mob;
    (void)action;
    conf_callback(user, "ContextGoalTickFn");
}
static HybridStatus conf_cb_EventFn(void *user, HybridContext *ctx, HybridEventHeader *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "EventFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_GeneratorBiomesFn(void *instance, HybridItems_BlockPos positions, HybridItemsMut_u32 out) {
    (void)instance;
    (void)positions;
    (void)out;
    conf_callback(NULL, "GeneratorBiomesFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_GeneratorCreateFn(void *user, const HybridGenWorld *world, void **instance) {
    (void)world;
    (void)instance;
    conf_callback(user, "GeneratorCreateFn");
    return HYBRID_STATUS_OK;
}
static void conf_cb_GeneratorDestroyFn(void *instance) {
    (void)instance;
    conf_callback(NULL, "GeneratorDestroyFn");
}
static HybridStatus conf_cb_GeneratorPopulateDataFn(void *instance, HybridItems_GenChunk chunks, HybridItems_GenBlockEntity blocks, const HybridByteSink *entities) {
    (void)instance;
    (void)chunks;
    (void)blocks;
    (void)entities;
    conf_callback(NULL, "GeneratorPopulateDataFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_GeneratorPopulateFn(void *instance, HybridItems_GenChunk chunks, const HybridByteSink *entities) {
    (void)instance;
    (void)chunks;
    (void)entities;
    conf_callback(NULL, "GeneratorPopulateFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_GeneratorStepFn(void *instance, uint32_t step, HybridItems_GenChunk chunks) {
    (void)instance;
    (void)step;
    (void)chunks;
    conf_callback(NULL, "GeneratorStepFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_GeneratorStepsFn(void *instance, HybridGenStepMask *out) {
    (void)instance;
    (void)out;
    conf_callback(NULL, "GeneratorStepsFn");
    return HYBRID_STATUS_OK;
}
static HybridBool conf_cb_GoalCheckFn(void *user, const HybridGoalMob *mob) {
    (void)mob;
    conf_callback(user, "GoalCheckFn");
    return 0;
}
static void conf_cb_GoalFn(void *user, const HybridGoalMob *mob) {
    (void)mob;
    conf_callback(user, "GoalFn");
}
static void conf_cb_GoalTickFn(void *user, const HybridGoalMob *mob, HybridGoalAction *action) {
    (void)mob;
    (void)action;
    conf_callback(user, "GoalTickFn");
}
static void conf_cb_HangReportFn(void *user, const HybridByteSink *sink) {
    (void)sink;
    conf_callback(user, "HangReportFn");
}
static HybridStatus conf_cb_PacketFn(void *user, HybridContext *ctx, HybridPacketEvent *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "PacketFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_PermissionFn(void *user, HybridUuid player, HybridStr node, uint32_t *out) {
    (void)player;
    (void)node;
    (void)out;
    conf_callback(user, "PermissionFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_PermissionWithLocationFn(void *user, HybridUuid player, HybridStr node, const HybridLocation *location, uint32_t *out) {
    (void)player;
    (void)node;
    (void)location;
    (void)out;
    conf_callback(user, "PermissionWithLocationFn");
    return HYBRID_STATUS_OK;
}
static void conf_cb_PlayerDataCloseFn(void *user) {
    conf_callback(user, "PlayerDataCloseFn");
}
static HybridStatus conf_cb_PlayerDataKnownFn(void *user, const HybridListSink_Uuid *out) {
    (void)out;
    conf_callback(user, "PlayerDataKnownFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_PlayerDataOpenFn(void *user, const HybridPlayerDataWorld *world) {
    (void)world;
    conf_callback(user, "PlayerDataOpenFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_PlayerDataReadFn(void *user, HybridUuid player, uint32_t record, const HybridByteSink *out) {
    (void)player;
    (void)record;
    (void)out;
    conf_callback(user, "PlayerDataReadFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_PlayerDataWriteFn(void *user, HybridUuid player, uint32_t record, HybridBytes data) {
    (void)player;
    (void)record;
    (void)data;
    conf_callback(user, "PlayerDataWriteFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_PopulateFn(void *user, const HybridGenWorld *world, HybridItems_GenChunk chunks) {
    (void)world;
    (void)chunks;
    conf_callback(user, "PopulateFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_RegistryEntryFn(void *user, HybridStr registry, HybridStr entry, HybridStr json, const HybridTextOut *out) {
    (void)registry;
    (void)entry;
    (void)json;
    (void)out;
    conf_callback(user, "RegistryEntryFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_SuggestFn(void *user, HybridContext *ctx, const HybridSuggestRequest *request, const HybridListSink_Str *sink) {
    (void)ctx;
    (void)request;
    (void)sink;
    conf_callback(user, "SuggestFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_TaskFn(void *user, HybridContext *ctx) {
    (void)ctx;
    conf_callback(user, "TaskFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_TransactionFn(void *user, HybridContext *ctx, const HybridTransactionEvent *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "TransactionFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_TransformBlockFn(void *user, HybridBlockPos pos, HybridBlockState current, HybridBlockState world, HybridBlockState *out) {
    (void)pos;
    (void)current;
    (void)world;
    (void)out;
    conf_callback(user, "TransformBlockFn");
    return HYBRID_STATUS_OK;
}
static HybridStatus conf_cb_TransformEntityFn(void *user, HybridStr data, const HybridTextOut *data_out, HybridBool *keep) {
    (void)data;
    (void)data_out;
    (void)keep;
    conf_callback(user, "TransformEntityFn");
    return HYBRID_STATUS_OK;
}

/* List sinks. */
static void conf_push_Aabb(void *state, const HybridAabb *item) { conf_pushed(state, item); }
static void conf_push_AdvancementInfo(void *state, const HybridAdvancementInfo *item) { conf_pushed(state, item); }
static void conf_push_AttributeModifier(void *state, const HybridAttributeModifier *item) { conf_pushed(state, item); }
static void conf_push_BedrockPlayer(void *state, const HybridBedrockPlayer *item) { conf_pushed(state, item); }
static void conf_push_BossBarInfo(void *state, const HybridBossBarInfo *item) { conf_pushed(state, item); }
static void conf_push_ClientInfo(void *state, const HybridClientInfo *item) { conf_pushed(state, item); }
static void conf_push_CriterionProgress(void *state, const HybridCriterionProgress *item) { conf_pushed(state, item); }
static void conf_push_DataValue(void *state, const HybridDataValue *item) { conf_pushed(state, item); }
static void conf_push_EntityBarInfo(void *state, const HybridEntityBarInfo *item) { conf_pushed(state, item); }
static void conf_push_EntityInfo(void *state, const HybridEntityInfo *item) { conf_pushed(state, item); }
static void conf_push_FeatureBlock(void *state, const HybridFeatureBlock *item) { conf_pushed(state, item); }
static void conf_push_GameInfo(void *state, const HybridGameInfo *item) { conf_pushed(state, item); }
static void conf_push_GoalInfo(void *state, const HybridGoalInfo *item) { conf_pushed(state, item); }
static void conf_push_ItemStack(void *state, const HybridItemStack *item) { conf_pushed(state, item); }
static void conf_push_KnownPlayer(void *state, const HybridKnownPlayer *item) { conf_pushed(state, item); }
static void conf_push_MerchantOffer(void *state, const HybridMerchantOffer *item) { conf_pushed(state, item); }
static void conf_push_ObjectiveInfo(void *state, const HybridObjectiveInfo *item) { conf_pushed(state, item); }
static void conf_push_PathPoint(void *state, const HybridPathPoint *item) { conf_pushed(state, item); }
static void conf_push_PlayerPosition(void *state, const HybridPlayerPosition *item) { conf_pushed(state, item); }
static void conf_push_PlayerSnapshot(void *state, const HybridPlayerSnapshot *item) { conf_pushed(state, item); }
static void conf_push_PluginEntry(void *state, const HybridPluginEntry *item) { conf_pushed(state, item); }
static void conf_push_PoiHit(void *state, const HybridPoiHit *item) { conf_pushed(state, item); }
static void conf_push_RaidInfo(void *state, const HybridRaidInfo *item) { conf_pushed(state, item); }
static void conf_push_Recipe(void *state, const HybridRecipe *item) { conf_pushed(state, item); }
static void conf_push_ScoreInfo(void *state, const HybridScoreInfo *item) { conf_pushed(state, item); }
static void conf_push_ServerCommand(void *state, const HybridServerCommand *item) { conf_pushed(state, item); }
static void conf_push_Str(void *state, const HybridStr *item) { conf_pushed(state, item); }
static void conf_push_StructureRef(void *state, const HybridStructureRef *item) { conf_pushed(state, item); }
static void conf_push_TeamInfo(void *state, const HybridTeamInfo *item) { conf_pushed(state, item); }
static void conf_push_TrimArea(void *state, const HybridTrimArea *item) { conf_pushed(state, item); }
static void conf_push_TrimChunk(void *state, const HybridTrimChunk *item) { conf_pushed(state, item); }
static void conf_push_TrimRegion(void *state, const HybridTrimRegion *item) { conf_pushed(state, item); }
static void conf_push_Uuid(void *state, const HybridUuid *item) { conf_pushed(state, item); }
static void conf_push_WorldHandle(void *state, const HybridWorldHandle *item) { conf_pushed(state, item); }
static void conf_push_WorldInfo(void *state, const HybridWorldInfo *item) { conf_pushed(state, item); }
static void conf_push_i64(void *state, const int64_t *item) { conf_pushed(state, item); }
static void conf_push_u32(void *state, const uint32_t *item) { conf_pushed(state, item); }

/* Records. */
static void conf_fill_Aabb(ConfCall *c, HybridAabb *r);
static void conf_fill_AccessEntry(ConfCall *c, HybridAccessEntry *r);
static void conf_fill_ActionSpec(ConfCall *c, HybridActionSpec *r);
static void conf_fill_AnimationSpec(ConfCall *c, HybridAnimationSpec *r);
static void conf_fill_AnvilState(ConfCall *c, HybridAnvilState *r);
static void conf_fill_AttributeModifier(ConfCall *c, HybridAttributeModifier *r);
static void conf_fill_BarSpec(ConfCall *c, HybridBarSpec *r);
static void conf_fill_BiomeSearch(ConfCall *c, HybridBiomeSearch *r);
static void conf_fill_BlockActionSpec(ConfCall *c, HybridBlockActionSpec *r);
static void conf_fill_BlockBox(ConfCall *c, HybridBlockBox *r);
static void conf_fill_BlockChange(ConfCall *c, HybridBlockChange *r);
static void conf_fill_BlockUpdate(ConfCall *c, HybridBlockUpdate *r);
static void conf_fill_BorderInfo(ConfCall *c, HybridBorderInfo *r);
static void conf_fill_BossBarState(ConfCall *c, HybridBossBarState *r);
static void conf_fill_Broadcast(ConfCall *c, HybridBroadcast *r);
static void conf_fill_ChatSpec(ConfCall *c, HybridChatSpec *r);
static void conf_fill_ChildPlugin(ConfCall *c, HybridChildPlugin *r);
static void conf_fill_ChunkData(ConfCall *c, HybridChunkData *r);
static void conf_fill_ChunkRequestSpec(ConfCall *c, HybridChunkRequestSpec *r);
static void conf_fill_ClientBorder(ConfCall *c, HybridClientBorder *r);
static void conf_fill_ClockInfo(ConfCall *c, HybridClockInfo *r);
static void conf_fill_CommandNode(ConfCall *c, HybridCommandNode *r);
static void conf_fill_CommandSpec(ConfCall *c, HybridCommandSpec *r);
static void conf_fill_ContextGoalSpec(ConfCall *c, HybridContextGoalSpec *r);
static void conf_fill_DamageSpec(ConfCall *c, HybridDamageSpec *r);
static void conf_fill_DataValue(ConfCall *c, HybridDataValue *r);
static void conf_fill_EffectSpec(ConfCall *c, HybridEffectSpec *r);
static void conf_fill_EntityBarState(ConfCall *c, HybridEntityBarState *r);
static void conf_fill_EquipmentItem(ConfCall *c, HybridEquipmentItem *r);
static void conf_fill_ExplosionSpec(ConfCall *c, HybridExplosionSpec *r);
static void conf_fill_FakeEntitySpec(ConfCall *c, HybridFakeEntitySpec *r);
static void conf_fill_FeatureSpec(ConfCall *c, HybridFeatureSpec *r);
static void conf_fill_GeneratorSpec(ConfCall *c, HybridGeneratorSpec *r);
static void conf_fill_GoalSpec(ConfCall *c, HybridGoalSpec *r);
static void conf_fill_HangReport(ConfCall *c, HybridHangReport *r);
static void conf_fill_Holder(ConfCall *c, HybridHolder *r);
static void conf_fill_HostedPlugin(ConfCall *c, HybridHostedPlugin *r);
static void conf_fill_LevelEventSpec(ConfCall *c, HybridLevelEventSpec *r);
static void conf_fill_Location(ConfCall *c, HybridLocation *r);
static void conf_fill_LookSpec(ConfCall *c, HybridLookSpec *r);
static void conf_fill_LootParams(ConfCall *c, HybridLootParams *r);
static void conf_fill_MapCursor(ConfCall *c, HybridMapCursor *r);
static void conf_fill_MapInfo(ConfCall *c, HybridMapInfo *r);
static void conf_fill_MapUpdate(ConfCall *c, HybridMapUpdate *r);
static void conf_fill_MenuSpec(ConfCall *c, HybridMenuSpec *r);
static void conf_fill_MenuTarget(ConfCall *c, HybridMenuTarget *r);
static void conf_fill_MerchantOffer(ConfCall *c, HybridMerchantOffer *r);
static void conf_fill_MoveQuery(ConfCall *c, HybridMoveQuery *r);
static void conf_fill_NpcSpec(ConfCall *c, HybridNpcSpec *r);
static void conf_fill_ObjectiveSpec(ConfCall *c, HybridObjectiveSpec *r);
static void conf_fill_Owner(ConfCall *c, HybridOwner *r);
static void conf_fill_PacketSpec(ConfCall *c, HybridPacketSpec *r);
static void conf_fill_ParticleSpec(ConfCall *c, HybridParticleSpec *r);
static void conf_fill_PatternKey(ConfCall *c, HybridPatternKey *r);
static void conf_fill_PlaceSpec(ConfCall *c, HybridPlaceSpec *r);
static void conf_fill_PlayerDataSpec(ConfCall *c, HybridPlayerDataSpec *r);
static void conf_fill_PopulatorSpec(ConfCall *c, HybridPopulatorSpec *r);
static void conf_fill_RaySpec(ConfCall *c, HybridRaySpec *r);
static void conf_fill_Recipe(ConfCall *c, HybridRecipe *r);
static void conf_fill_RecipeChoice(ConfCall *c, HybridRecipeChoice *r);
static void conf_fill_RecipeIngredient(ConfCall *c, HybridRecipeIngredient *r);
static void conf_fill_RegistryModifierSpec(ConfCall *c, HybridRegistryModifierSpec *r);
static void conf_fill_ResourcePackSpec(ConfCall *c, HybridResourcePackSpec *r);
static void conf_fill_ScoreSpec(ConfCall *c, HybridScoreSpec *r);
static void conf_fill_Sender(ConfCall *c, HybridSender *r);
static void conf_fill_ServerLink(ConfCall *c, HybridServerLink *r);
static void conf_fill_ShownEffect(ConfCall *c, HybridShownEffect *r);
static void conf_fill_SignSpec(ConfCall *c, HybridSignSpec *r);
static void conf_fill_SlotItem(ConfCall *c, HybridSlotItem *r);
static void conf_fill_SoundSpec(ConfCall *c, HybridSoundSpec *r);
static void conf_fill_SpawnSpec(ConfCall *c, HybridSpawnSpec *r);
static void conf_fill_StructureTransformer(ConfCall *c, HybridStructureTransformer *r);
static void conf_fill_SubscribeSpec(ConfCall *c, HybridSubscribeSpec *r);
static void conf_fill_TabEntry(ConfCall *c, HybridTabEntry *r);
static void conf_fill_TaskSpec(ConfCall *c, HybridTaskSpec *r);
static void conf_fill_TeamSpec(ConfCall *c, HybridTeamSpec *r);
static void conf_fill_TitleSpec(ConfCall *c, HybridTitleSpec *r);
static void conf_fill_ToastSpec(ConfCall *c, HybridToastSpec *r);
static void conf_fill_TransactionSpec(ConfCall *c, HybridTransactionSpec *r);
static void conf_fill_Value(ConfCall *c, HybridValue *r);
static void conf_fill_WorldCreate(ConfCall *c, HybridWorldCreate *r);
static void conf_fill_Aabb(ConfCall *c, HybridAabb *r) {
    memset(r, 0, sizeof *r);
    r->min = conf_vec3(c);
    r->max = conf_vec3(c);
}
static void conf_fill_AccessEntry(ConfCall *c, HybridAccessEntry *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->list = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->player = conf_uuid(c);
    r->name = conf_str(c);
    r->reason = conf_str(c);
}
static void conf_fill_ActionSpec(ConfCall *c, HybridActionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->action = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->arg = (int64_t)conf_int(c, sizeof(int64_t));
    r->target = conf_uuid(c);
    r->pos = conf_pos(c);
    r->data = conf_str(c);
}
static void conf_fill_AnimationSpec(ConfCall *c, HybridAnimationSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->target = (int32_t)conf_int(c, sizeof(int32_t));
    r->amount = (int32_t)conf_int(c, sizeof(int32_t));
    r->yaw = (float)conf_float(c);
    r->data = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_AnvilState(ConfCall *c, HybridAnvilState *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->repair_item_count_cost = (int32_t)conf_int(c, sizeof(int32_t));
    r->maximum_repair_cost = (int32_t)conf_int(c, sizeof(int32_t));
    r->bypass_enchantment_level_restriction = conf_bool(c);
}
static void conf_fill_AttributeModifier(ConfCall *c, HybridAttributeModifier *r) {
    memset(r, 0, sizeof *r);
    r->id = conf_str(c);
    r->amount = (double)conf_float(c);
    r->operation = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_BarSpec(ConfCall *c, HybridBarSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->name = conf_text(c);
    r->progress = (float)conf_float(c);
    r->color = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->style = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_BiomeSearch(ConfCall *c, HybridBiomeSearch *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->from = conf_pos(c);
    r->biomes = conf_str(c);
    r->radius = (int32_t)conf_int(c, sizeof(int32_t));
    r->horizontal_step = (int32_t)conf_int(c, sizeof(int32_t));
    r->vertical_step = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_BlockActionSpec(ConfCall *c, HybridBlockActionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->action = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->arg = (int64_t)conf_int(c, sizeof(int64_t));
    r->target = conf_uuid(c);
    r->at = conf_pos(c);
    r->data = conf_str(c);
}
static void conf_fill_BlockBox(ConfCall *c, HybridBlockBox *r) {
    memset(r, 0, sizeof *r);
    r->min = conf_pos(c);
    r->max = conf_pos(c);
}
static void conf_fill_BlockChange(ConfCall *c, HybridBlockChange *r) {
    memset(r, 0, sizeof *r);
    r->pos = conf_pos(c);
    r->state = conf_state(c);
}
static void conf_fill_BlockUpdate(ConfCall *c, HybridBlockUpdate *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->state = conf_state(c);
    r->mode = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->force = conf_bool(c);
    r->identity = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->nbt = conf_bytes(c);
    { HybridStr *e6 = (HybridStr *)conf_alloc(c, 1 * sizeof *e6);
    e6[0] = conf_str(c);
    r->remove.ptr = e6; r->remove.len = conf_count(c, 1); }
}
static void conf_fill_BorderInfo(ConfCall *c, HybridBorderInfo *r) {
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
static void conf_fill_BossBarState(ConfCall *c, HybridBossBarState *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->value = (int32_t)conf_int(c, sizeof(int32_t));
    r->max = (int32_t)conf_int(c, sizeof(int32_t));
    r->color = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->style = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->visible = conf_bool(c);
}
static void conf_fill_Broadcast(ConfCall *c, HybridBroadcast *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->range = (double)conf_float(c);
    r->except = conf_uuid(c);
}
static void conf_fill_ChatSpec(ConfCall *c, HybridChatSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->chat_type = conf_str(c);
    r->message = conf_text(c);
    r->sender = conf_text(c);
    r->target = conf_text(c);
}
static void conf_fill_ChildPlugin(ConfCall *c, HybridChildPlugin *r) {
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
static void conf_fill_ChunkData(ConfCall *c, HybridChunkData *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->x = (int32_t)conf_int(c, sizeof(int32_t));
    r->z = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    { HybridChunkSection *e4 = (HybridChunkSection *)conf_alloc(c, 4 * sizeof *e4);
    r->sections.ptr = e4; r->sections.len = conf_count(c, 4); }
    r->block_entities_out = NULL;
    r->block_entities_in = conf_bytes(c);
    r->changed = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_ChunkRequestSpec(ConfCall *c, HybridChunkRequestSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->run = conf_cb_TaskFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_ClientBorder(ConfCall *c, HybridClientBorder *r) {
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
static void conf_fill_ClockInfo(ConfCall *c, HybridClockInfo *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->total_ticks = (int64_t)conf_int(c, sizeof(int64_t));
    r->rate = (float)conf_float(c);
    r->paused = conf_bool(c);
}
static void conf_fill_CommandNode(ConfCall *c, HybridCommandNode *r) {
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
static void conf_fill_CommandSpec(ConfCall *c, HybridCommandSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    { HybridCommandNode *e1 = (HybridCommandNode *)conf_alloc(c, 1 * sizeof *e1);
    conf_fill_CommandNode(c, &e1[0]);
    r->nodes.ptr = e1; r->nodes.len = conf_count(c, 1); }
    r->execute = conf_cb_CommandFn;
    r->suggest = conf_cb_SuggestFn;
    r->user = conf_user(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_ContextGoalSpec(ConfCall *c, HybridContextGoalSpec *r) {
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
static void conf_fill_DamageSpec(ConfCall *c, HybridDamageSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = conf_key(c);
    r->causing = conf_uuid(c);
    r->direct = conf_uuid(c);
    r->has_pos = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->pos = conf_vec3(c);
}
static void conf_fill_DataValue(ConfCall *c, HybridDataValue *r) {
    memset(r, 0, sizeof *r);
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->bytes = conf_bytes(c);
}
static void conf_fill_EffectSpec(ConfCall *c, HybridEffectSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->effect = conf_key(c);
    r->duration_ticks = (int32_t)conf_int(c, sizeof(int32_t));
    r->amplifier = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_EntityBarState(ConfCall *c, HybridEntityBarState *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->progress = (float)conf_float(c);
    r->color = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->style = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->visible = conf_bool(c);
}
static void conf_fill_EquipmentItem(ConfCall *c, HybridEquipmentItem *r) {
    memset(r, 0, sizeof *r);
    r->slot = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->stack = conf_stack(c);
}
static void conf_fill_ExplosionSpec(ConfCall *c, HybridExplosionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->center = conf_vec3(c);
    r->radius = (float)conf_float(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->source = conf_uuid(c);
}
static void conf_fill_FakeEntitySpec(ConfCall *c, HybridFakeEntitySpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = conf_key(c);
    r->uuid = conf_uuid(c);
    conf_fill_Location(c, &r->at);
    r->nbt = conf_bytes(c);
    r->range = (double)conf_float(c);
}
static void conf_fill_FeatureSpec(ConfCall *c, HybridFeatureSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->feature = conf_str(c);
    r->origin = conf_pos(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->seed = (int64_t)conf_int(c, sizeof(int64_t));
}
static void conf_fill_GeneratorSpec(ConfCall *c, HybridGeneratorSpec *r) {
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
}
static void conf_fill_GoalSpec(ConfCall *c, HybridGoalSpec *r) {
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
static void conf_fill_HangReport(ConfCall *c, HybridHangReport *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->write = conf_cb_HangReportFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_Holder(ConfCall *c, HybridHolder *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->entity = conf_uuid(c);
    r->pos = conf_pos(c);
    r->world = conf_world(c);
    r->container = (uint64_t)conf_uint(c, sizeof(uint64_t));
}
static void conf_fill_HostedPlugin(ConfCall *c, HybridHostedPlugin *r) {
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
static void conf_fill_LevelEventSpec(ConfCall *c, HybridLevelEventSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->pos = conf_pos(c);
    r->event = (int32_t)conf_int(c, sizeof(int32_t));
    r->data = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_Location(ConfCall *c, HybridLocation *r) {
    memset(r, 0, sizeof *r);
    r->world = conf_world(c);
    r->pos = conf_vec3(c);
    r->yaw = (float)conf_float(c);
    r->pitch = (float)conf_float(c);
}
static void conf_fill_LookSpec(ConfCall *c, HybridLookSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->anchor = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->pos = conf_vec3(c);
    r->entity = (int32_t)conf_int(c, sizeof(int32_t));
    r->entity_anchor = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_LootParams(ConfCall *c, HybridLootParams *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->origin = conf_vec3(c);
    r->entity = conf_uuid(c);
    r->killer = conf_uuid(c);
    r->luck = (float)conf_float(c);
    r->seed = (int64_t)conf_int(c, sizeof(int64_t));
}
static void conf_fill_MapCursor(ConfCall *c, HybridMapCursor *r) {
    memset(r, 0, sizeof *r);
    r->kind = conf_key(c);
    r->x = (int32_t)conf_int(c, sizeof(int32_t));
    r->z = (int32_t)conf_int(c, sizeof(int32_t));
    r->rotation = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->name = conf_text(c);
}
static void conf_fill_MapInfo(ConfCall *c, HybridMapInfo *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->scale = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->center_x = (int32_t)conf_int(c, sizeof(int32_t));
    r->center_z = (int32_t)conf_int(c, sizeof(int32_t));
    r->dimension = conf_key(c);
}
static void conf_fill_MapUpdate(ConfCall *c, HybridMapUpdate *r) {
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
    { HybridMapCursor *e10 = (HybridMapCursor *)conf_alloc(c, 1 * sizeof *e10);
    conf_fill_MapCursor(c, &e10[0]);
    r->cursors.ptr = e10; r->cursors.len = conf_count(c, 1); }
}
static void conf_fill_MenuSpec(ConfCall *c, HybridMenuSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->menu_type = conf_str(c);
    r->title = conf_text(c);
    { HybridSlotItem *e3 = (HybridSlotItem *)conf_alloc(c, 1 * sizeof *e3);
    conf_fill_SlotItem(c, &e3[0]);
    r->items.ptr = e3; r->items.len = conf_count(c, 1); }
    r->container = (uint64_t)conf_uint(c, sizeof(uint64_t));
    r->bound = conf_bool(c);
    r->block = conf_pos(c);
    r->offers = conf_str(c);
}
static void conf_fill_MenuTarget(ConfCall *c, HybridMenuTarget *r) {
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
static void conf_fill_MerchantOffer(ConfCall *c, HybridMerchantOffer *r) {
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
static void conf_fill_MoveQuery(ConfCall *c, HybridMoveQuery *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    conf_fill_Aabb(c, &r->bounds);
    r->movement = conf_vec3(c);
    r->step_height = (float)conf_float(c);
}
static void conf_fill_NpcSpec(ConfCall *c, HybridNpcSpec *r) {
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
static void conf_fill_ObjectiveSpec(ConfCall *c, HybridObjectiveSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->name = conf_str(c);
    r->display = conf_text(c);
    r->render_type = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->number_format = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->format_value = conf_text(c);
}
static void conf_fill_Owner(ConfCall *c, HybridOwner *r) {
    memset(r, 0, sizeof *r);
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->world = conf_world(c);
    r->pos = conf_pos(c);
    r->entity = conf_uuid(c);
}
static void conf_fill_PacketSpec(ConfCall *c, HybridPacketSpec *r) {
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
}
static void conf_fill_ParticleSpec(ConfCall *c, HybridParticleSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->particle = conf_str(c);
    r->pos = conf_vec3(c);
    r->delta = conf_vec3(c);
    r->speed = (float)conf_float(c);
    r->count = (int32_t)conf_int(c, sizeof(int32_t));
    r->force = conf_bool(c);
}
static void conf_fill_PatternKey(ConfCall *c, HybridPatternKey *r) {
    memset(r, 0, sizeof *r);
    r->symbol = (uint32_t)conf_uint(c, sizeof(uint32_t));
    conf_fill_RecipeIngredient(c, &r->ingredient);
}
static void conf_fill_PlaceSpec(ConfCall *c, HybridPlaceSpec *r) {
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
static void conf_fill_PlayerDataSpec(ConfCall *c, HybridPlayerDataSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->user = conf_user(c);
    r->open = conf_cb_PlayerDataOpenFn;
    r->read = conf_cb_PlayerDataReadFn;
    r->write = conf_cb_PlayerDataWriteFn;
    r->known = conf_cb_PlayerDataKnownFn;
    r->close = conf_cb_PlayerDataCloseFn;
}
static void conf_fill_PopulatorSpec(ConfCall *c, HybridPopulatorSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->stage = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->user = conf_user(c);
    r->populate = conf_cb_PopulateFn;
}
static void conf_fill_RaySpec(ConfCall *c, HybridRaySpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->from = conf_vec3(c);
    r->to = conf_vec3(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->ignore = conf_uuid(c);
}
static void conf_fill_Recipe(ConfCall *c, HybridRecipe *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->key = conf_str(c);
    r->recipe_type = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->category = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->group = conf_str(c);
    r->result = conf_stack(c);
    { HybridStr *e6 = (HybridStr *)conf_alloc(c, 1 * sizeof *e6);
    e6[0] = conf_str(c);
    r->pattern.ptr = e6; r->pattern.len = conf_count(c, 1); }
    { HybridPatternKey *e9 = (HybridPatternKey *)conf_alloc(c, 1 * sizeof *e9);
    conf_fill_PatternKey(c, &e9[0]);
    r->keys.ptr = e9; r->keys.len = conf_count(c, 1); }
    { HybridRecipeIngredient *e12 = (HybridRecipeIngredient *)conf_alloc(c, 1 * sizeof *e12);
    conf_fill_RecipeIngredient(c, &e12[0]);
    r->ingredients.ptr = e12; r->ingredients.len = conf_count(c, 1); }
    r->experience = (float)conf_float(c);
    r->cooking_time = (int32_t)conf_int(c, sizeof(int32_t));
    r->show_notification = conf_bool(c);
    r->trim_pattern = conf_str(c);
}
static void conf_fill_RecipeChoice(ConfCall *c, HybridRecipeChoice *r) {
    memset(r, 0, sizeof *r);
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->key = conf_str(c);
}
static void conf_fill_RecipeIngredient(ConfCall *c, HybridRecipeIngredient *r) {
    memset(r, 0, sizeof *r);
    { HybridRecipeChoice *e0 = (HybridRecipeChoice *)conf_alloc(c, 1 * sizeof *e0);
    conf_fill_RecipeChoice(c, &e0[0]);
    r->choices.ptr = e0; r->choices.len = conf_count(c, 1); }
}
static void conf_fill_RegistryModifierSpec(ConfCall *c, HybridRegistryModifierSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->registry = conf_str(c);
    r->entry = conf_str(c);
    r->run = conf_cb_RegistryEntryFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_ResourcePackSpec(ConfCall *c, HybridResourcePackSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->id = conf_uuid(c);
    r->url = conf_str(c);
    r->hash = conf_str(c);
    r->prompt = conf_text(c);
    r->required = conf_bool(c);
}
static void conf_fill_ScoreSpec(ConfCall *c, HybridScoreSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->value = (int32_t)conf_int(c, sizeof(int32_t));
    r->display = conf_text(c);
    r->number_format = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->format_value = conf_text(c);
}
static void conf_fill_Sender(ConfCall *c, HybridSender *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->entity = conf_uuid(c);
    r->world = conf_world(c);
    r->pos = conf_vec3(c);
}
static void conf_fill_ServerLink(ConfCall *c, HybridServerLink *r) {
    memset(r, 0, sizeof *r);
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->label = conf_text(c);
    r->url = conf_str(c);
}
static void conf_fill_ShownEffect(ConfCall *c, HybridShownEffect *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->effect = conf_key(c);
    r->amplifier = (int32_t)conf_int(c, sizeof(int32_t));
    r->duration = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_SignSpec(ConfCall *c, HybridSignSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    { HybridText *e1 = (HybridText *)conf_alloc(c, 1 * sizeof *e1);
    e1[0] = conf_text(c);
    r->front.ptr = e1; r->front.len = conf_count(c, 1); }
    { HybridText *e4 = (HybridText *)conf_alloc(c, 1 * sizeof *e4);
    e4[0] = conf_text(c);
    r->back.ptr = e4; r->back.len = conf_count(c, 1); }
    r->color = conf_str(c);
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_SlotItem(ConfCall *c, HybridSlotItem *r) {
    memset(r, 0, sizeof *r);
    r->slot = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->stack = conf_stack(c);
}
static void conf_fill_SoundSpec(ConfCall *c, HybridSoundSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->sound = conf_str(c);
    r->source = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->pos = conf_vec3(c);
    r->volume = (float)conf_float(c);
    r->pitch = (float)conf_float(c);
    r->seed = (int64_t)conf_int(c, sizeof(int64_t));
}
static void conf_fill_SpawnSpec(ConfCall *c, HybridSpawnSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = conf_key(c);
    r->pos = conf_vec3(c);
    r->yaw = (float)conf_float(c);
    r->pitch = (float)conf_float(c);
    r->nbt = conf_str(c);
}
static void conf_fill_StructureTransformer(ConfCall *c, HybridStructureTransformer *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->user = conf_user(c);
    r->block = conf_cb_TransformBlockFn;
    r->entity = conf_cb_TransformEntityFn;
    r->drop = conf_drop;
}
static void conf_fill_SubscribeSpec(ConfCall *c, HybridSubscribeSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->kind = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->priority = (int32_t)conf_int(c, sizeof(int32_t));
    r->flags = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->run = conf_cb_EventFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_TabEntry(ConfCall *c, HybridTabEntry *r) {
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
static void conf_fill_TaskSpec(ConfCall *c, HybridTaskSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    conf_fill_Owner(c, &r->owner);
    r->delay_ticks = (uint64_t)conf_uint(c, sizeof(uint64_t));
    r->period_ticks = (uint64_t)conf_uint(c, sizeof(uint64_t));
    r->run = conf_cb_TaskFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
    r->retired = conf_cb_TaskFn;
}
static void conf_fill_TeamSpec(ConfCall *c, HybridTeamSpec *r) {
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
static void conf_fill_TitleSpec(ConfCall *c, HybridTitleSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->title = conf_text(c);
    r->subtitle = conf_text(c);
    r->fade_in_ticks = (int32_t)conf_int(c, sizeof(int32_t));
    r->stay_ticks = (int32_t)conf_int(c, sizeof(int32_t));
    r->fade_out_ticks = (int32_t)conf_int(c, sizeof(int32_t));
}
static void conf_fill_ToastSpec(ConfCall *c, HybridToastSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->icon = conf_stack(c);
    r->title = conf_text(c);
    r->frame = (uint32_t)conf_uint(c, sizeof(uint32_t));
}
static void conf_fill_TransactionSpec(ConfCall *c, HybridTransactionSpec *r) {
    memset(r, 0, sizeof *r);
    r->size = (uint32_t)sizeof *r;
    r->run = conf_cb_TransactionFn;
    r->drop = conf_drop;
    r->user = conf_user(c);
}
static void conf_fill_Value(ConfCall *c, HybridValue *r) {
    memset(r, 0, sizeof *r);
    r->tag = (uint32_t)conf_uint(c, sizeof(uint32_t));
    r->i = (int64_t)conf_int(c, sizeof(int64_t));
    r->f = (double)conf_float(c);
    r->v = conf_vec3(c);
    r->uuid = conf_uuid(c);
    r->key = conf_key(c);
    r->text = conf_str(c);
}
static void conf_fill_WorldCreate(ConfCall *c, HybridWorldCreate *r) {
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
static HybridStatus conf_call_Lifecycle_data_dir(ConfCall *c, const void *table) {
    const HybridLifecycle *t = (const HybridLifecycle *)table;
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->data_dir(c->plugin, out));
}

static HybridStatus conf_call_Lifecycle_plugins(ConfCall *c, const void *table) {
    const HybridLifecycle *t = (const HybridLifecycle *)table;
    HybridListSink_PluginEntry sink = {(uint32_t)sizeof sink, c, conf_push_PluginEntry};
    const HybridListSink_PluginEntry *out = &sink;
    return conf_done(c, t->plugins(c->plugin, out));
}

static HybridStatus conf_call_Lifecycle_provide_service(ConfCall *c, const void *table) {
    const HybridLifecycle *t = (const HybridLifecycle *)table;
    HybridStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const void *a3;
    a3 = conf_pointer(c);
    return conf_done(c, t->provide_service(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Lifecycle_withdraw_service(ConfCall *c, const void *table) {
    const HybridLifecycle *t = (const HybridLifecycle *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->withdraw_service(c->plugin, a1));
}

static HybridStatus conf_call_Lifecycle_find_service(ConfCall *c, const void *table) {
    const HybridLifecycle *t = (const HybridLifecycle *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridServiceInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridServiceInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->find_service(c->plugin, a1, out));
}

static HybridStatus conf_call_Lifecycle_keep_awake(ConfCall *c, const void *table) {
    const HybridLifecycle *t = (const HybridLifecycle *)table;
    HybridBool a1;
    a1 = conf_bool(c);
    return conf_done(c, t->keep_awake(c->plugin, a1));
}

static HybridStatus conf_call_Data_config_load(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->config_load(c->plugin, a1));
}

static HybridStatus conf_call_Data_config_string(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->config_string(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_config_int(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { int64_t v; uint8_t canary[CONF_CANARY]; } o;
    int64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->config_int(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_config_float(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { double v; uint8_t canary[CONF_CANARY]; } o;
    double *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->config_float(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_config_bool(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->config_bool(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_config_toml(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->config_toml(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_config_set(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->config_set(c->plugin, a1, a2));
}

static HybridStatus conf_call_Data_config_save(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    return conf_done(c, t->config_save(c->plugin));
}

static HybridStatus conf_call_Data_server_rule(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->server_rule(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_key(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridKey v; uint8_t canary[CONF_CANARY]; } o;
    HybridKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->key(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_key_name(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridKey a1;
    a1 = conf_key(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->key_name(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_registry_entries(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->registry_entries(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_registry_entry(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->registry_entry(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Data_registry_tags(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->registry_tags(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_tag_entries(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->tag_entries(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Data_data_pack_dir(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->data_pack_dir(c->plugin, out));
}

static HybridStatus conf_call_Data_data_packs(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->data_packs(c->plugin, out));
}

static HybridStatus conf_call_Data_block_type(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridKey a1;
    a1 = conf_key(c);
    struct { HybridBlockTypeInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridBlockTypeInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->block_type(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_item_type(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridKey a1;
    a1 = conf_key(c);
    struct { HybridItemTypeInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemTypeInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->item_type(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_block_state_info(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridBlockState a1;
    a1 = conf_state(c);
    struct { HybridBlockStateInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridBlockStateInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->block_state_info(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_entity_type(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridKey a1;
    a1 = conf_key(c);
    struct { HybridEntityTypeInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridEntityTypeInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->entity_type(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_attribute(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridKey a1;
    a1 = conf_key(c);
    struct { HybridAttributeInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridAttributeInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->attribute(c->plugin, a1, out));
}

static HybridStatus conf_call_Data_modify_registry(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    const HybridRegistryModifierSpec *a1;
    { HybridRegistryModifierSpec *p1 = (HybridRegistryModifierSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_RegistryModifierSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->modify_registry(c->plugin, a1));
}

static HybridStatus conf_call_Data_game(ConfCall *c, const void *table) {
    const HybridData *t = (const HybridData *)table;
    HybridListSink_GameInfo sink = {(uint32_t)sizeof sink, c, conf_push_GameInfo};
    const HybridListSink_GameInfo *out = &sink;
    return conf_done(c, t->game(c->plugin, out));
}

static HybridStatus conf_call_Events_subscribe(ConfCall *c, const void *table) {
    const HybridEvents *t = (const HybridEvents *)table;
    const HybridSubscribeSpec *a1;
    { HybridSubscribeSpec *p1 = (HybridSubscribeSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_SubscribeSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->subscribe(c->plugin, a1, out));
}

static HybridStatus conf_call_Events_unsubscribe(ConfCall *c, const void *table) {
    const HybridEvents *t = (const HybridEvents *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->unsubscribe(c->plugin, a1));
}

static HybridStatus conf_call_Events_kind_of(ConfCall *c, const void *table) {
    const HybridEvents *t = (const HybridEvents *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->kind_of(c->plugin, a1, out));
}

static HybridStatus conf_call_Events_fire(ConfCall *c, const void *table) {
    const HybridEvents *t = (const HybridEvents *)table;
    HybridContext *a1;
    a1 = conf_ctx(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridBytes a3;
    a3 = conf_bytes(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->fire(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Events_fired_kinds(ConfCall *c, const void *table) {
    const HybridEvents *t = (const HybridEvents *)table;
    HybridListSink_u32 sink = {(uint32_t)sizeof sink, c, conf_push_u32};
    const HybridListSink_u32 *out = &sink;
    return conf_done(c, t->fired_kinds(c->plugin, out));
}

static HybridStatus conf_call_Events_take_stages(ConfCall *c, const void *table) {
    const HybridEvents *t = (const HybridEvents *)table;
    HybridContext *a1;
    a1 = conf_ctx(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->take_stages(c->plugin, a1, out));
}

static HybridStatus conf_call_Events_fire_voice(ConfCall *c, const void *table) {
    const HybridEvents *t = (const HybridEvents *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridBool a3;
    a3 = conf_bool(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->fire_voice(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Commands_add(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    const HybridCommandSpec *a1;
    { HybridCommandSpec *p1 = (HybridCommandSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_CommandSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->add(c->plugin, a1));
}

static HybridStatus conf_call_Commands_run_console(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->run_console(c->plugin, a1));
}

static HybridStatus conf_call_Commands_update(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->update(c->plugin, a1));
}

static HybridStatus conf_call_Commands_register_permission(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->register_permission(c->plugin, a1, a2));
}

static HybridStatus conf_call_Commands_has_permission(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->has_permission(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Commands_run(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridSender *a2;
    { HybridSender *p3 = (HybridSender *)conf_alloc(c, sizeof *p3);
    conf_fill_Sender(c, &(*p3));
    a2 = p3; }
    HybridStr a3;
    a3 = conf_str(c);
    struct { HybridCommandResult v; uint8_t canary[CONF_CANARY]; } o;
    HybridCommandResult *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->run(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Commands_server_commands(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridListSink_ServerCommand sink = {(uint32_t)sizeof sink, c, conf_push_ServerCommand};
    const HybridListSink_ServerCommand *out = &sink;
    return conf_done(c, t->server_commands(c->plugin, out));
}

static HybridStatus conf_call_Commands_grant(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridBool a3;
    a3 = conf_bool(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->grant(c->plugin, a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Commands_revoke(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->revoke(c->plugin, a1));
}

static HybridStatus conf_call_Commands_remove(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->remove(c->plugin, a1, out));
}

static HybridStatus conf_call_Commands_storage(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridStr a1;
    a1 = conf_str(c);
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->storage(c->plugin, a1, out));
}

static HybridStatus conf_call_Commands_set_storage(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->set_storage(c->plugin, a1, a2));
}

static HybridStatus conf_call_Commands_storage_keys(ConfCall *c, const void *table) {
    const HybridCommands *t = (const HybridCommands *)table;
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->storage_keys(c->plugin, out));
}

static HybridStatus conf_call_Players_online(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->online(c->plugin, out));
}

static HybridStatus conf_call_Players_find(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->find(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_name(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->name(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_info(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridPlayerInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridPlayerInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->info(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_client(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_ClientInfo sink = {(uint32_t)sizeof sink, c, conf_push_ClientInfo};
    const HybridListSink_ClientInfo *out = &sink;
    return conf_done(c, t->client(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_send_message(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->send_message(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_send_action_bar(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->send_action_bar(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_send_title(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridTitleSpec *a2;
    { HybridTitleSpec *p3 = (HybridTitleSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_TitleSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->send_title(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_set_tab_list(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    HybridText a3;
    a3 = conf_text(c);
    return conf_done(c, t->set_tab_list(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Players_play_sound(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridSoundSpec *a2;
    { HybridSoundSpec *p3 = (HybridSoundSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_SoundSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->play_sound(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_stop_sound(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->stop_sound(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Players_spawn_particle(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridParticleSpec *a2;
    { HybridParticleSpec *p3 = (HybridParticleSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ParticleSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->spawn_particle(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_kick(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->kick(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_transfer(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->transfer(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Players_move_to(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridLocation *a2;
    { HybridLocation *p3 = (HybridLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->move_to(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_saved_data(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->saved_data(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_save_data(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->save_data(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_state(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridPlayerState v; uint8_t canary[CONF_CANARY]; } o;
    HybridPlayerState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->state(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Players_statistic(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->statistic(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Players_set_statistic(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_statistic(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Players_advancement_done(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->advancement_done(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Players_set_advancement(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    HybridBool a4;
    a4 = conf_bool(c);
    return conf_done(c, t->set_advancement(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_Players_set_entity_hidden(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->set_entity_hidden(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Players_show_dialog(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->show_dialog(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Players_clear_dialog(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->clear_dialog(conf_ctx(c), a1));
}

static HybridStatus conf_call_Players_chat(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->chat(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Players_send_block_changes(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItems_BlockChange a2;
    { HybridBlockChange *e3 = (HybridBlockChange *)conf_alloc(c, 1 * sizeof *e3);
    conf_fill_BlockChange(c, &e3[0]);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    return conf_done(c, t->send_block_changes(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_send_sign(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    const HybridSignSpec *a3;
    { HybridSignSpec *p5 = (HybridSignSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_SignSpec(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->send_sign(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Players_send_equipment(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridItems_EquipmentItem a3;
    { HybridEquipmentItem *e5 = (HybridEquipmentItem *)conf_alloc(c, 1 * sizeof *e5);
    conf_fill_EquipmentItem(c, &e5[0]);
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    return conf_done(c, t->send_equipment(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Players_push_resource_pack(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridResourcePackSpec *a2;
    { HybridResourcePackSpec *p3 = (HybridResourcePackSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ResourcePackSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->push_resource_pack(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_pop_resource_pack(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->pop_resource_pack(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Players_set_list_name(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_list_name(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_set_list_order(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_list_order(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_cooldown(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->cooldown(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Players_set_cooldown(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_cooldown(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Players_open_book(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItemStack a2;
    a2 = conf_stack(c);
    return conf_done(c, t->open_book(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Players_open_sign(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->open_sign(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Players_play_times(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridPlayTimes v; uint8_t canary[CONF_CANARY]; } o;
    HybridPlayTimes *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->play_times(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_set_profile(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->set_profile(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Players_open_merchant(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->open_merchant(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Players_sent_chunks(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_i64 sink = {(uint32_t)sizeof sink, c, conf_push_i64};
    const HybridListSink_i64 *out = &sink;
    return conf_done(c, t->sent_chunks(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Players_position(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridPlayerPosition v; uint8_t canary[CONF_CANARY]; } o;
    HybridPlayerPosition *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->position(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_positions(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridListSink_PlayerPosition sink = {(uint32_t)sizeof sink, c, conf_push_PlayerPosition};
    const HybridListSink_PlayerPosition *out = &sink;
    return conf_done(c, t->positions(c->plugin, out));
}

static HybridStatus conf_call_Players_set_display_name(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_display_name(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_profile_properties(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->profile_properties(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_load_data(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->load_data(conf_ctx(c), a1));
}

static HybridStatus conf_call_Players_refresh(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->refresh(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Players_save_live(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->save_live(conf_ctx(c), a1));
}

static HybridStatus conf_call_Players_known(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridListSink_KnownPlayer sink = {(uint32_t)sizeof sink, c, conf_push_KnownPlayer};
    const HybridListSink_KnownPlayer *out = &sink;
    return conf_done(c, t->known(c->plugin, out));
}

static HybridStatus conf_call_Players_send_chat(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridChatSpec *a2;
    { HybridChatSpec *p3 = (HybridChatSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ChatSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->send_chat(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_delete_chat(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->delete_chat(c->plugin, a1, a2));
}

static HybridStatus conf_call_Players_resend_inventory(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->resend_inventory(conf_ctx(c), a1));
}

static HybridStatus conf_call_Players_request_respawn(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->request_respawn(conf_ctx(c), a1));
}

static HybridStatus conf_call_Players_spectator_target(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spectator_target(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Players_move_now(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridLocation *a2;
    { HybridLocation *p3 = (HybridLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->move_now(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Players_hidden_by_default(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->hidden_by_default(c->plugin, out));
}

static HybridStatus conf_call_Players_snapshot(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridPlayerSnapshot v; uint8_t canary[CONF_CANARY]; } o;
    HybridPlayerSnapshot *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->snapshot(c->plugin, a1, out));
}

static HybridStatus conf_call_Players_snapshots(ConfCall *c, const void *table) {
    const HybridPlayers *t = (const HybridPlayers *)table;
    HybridListSink_PlayerSnapshot sink = {(uint32_t)sizeof sink, c, conf_push_PlayerSnapshot};
    const HybridListSink_PlayerSnapshot *out = &sink;
    return conf_done(c, t->snapshots(c->plugin, out));
}

static HybridStatus conf_call_Scoreboard_objective_add(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridText a3;
    a3 = conf_text(c);
    return conf_done(c, t->objective_add(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Scoreboard_objective_remove(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->objective_remove(c->plugin, a1));
}

static HybridStatus conf_call_Scoreboard_objective_display(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->objective_display(c->plugin, a1, a2));
}

static HybridStatus conf_call_Scoreboard_score(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->score(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Scoreboard_score_set(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->score_set(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Scoreboard_score_reset(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->score_reset(c->plugin, a1, a2));
}

static HybridStatus conf_call_Scoreboard_team_add(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->team_add(c->plugin, a1));
}

static HybridStatus conf_call_Scoreboard_team_remove(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->team_remove(c->plugin, a1));
}

static HybridStatus conf_call_Scoreboard_team_join(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->team_join(c->plugin, a1, a2));
}

static HybridStatus conf_call_Scoreboard_team_leave(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->team_leave(c->plugin, a1));
}

static HybridStatus conf_call_Scoreboard_team_set(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->team_set(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Scoreboard_team_of(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->team_of(c->plugin, a1, out));
}

static HybridStatus conf_call_Scoreboard_teams(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->teams(c->plugin, out));
}

static HybridStatus conf_call_Scoreboard_team(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridListSink_TeamInfo sink = {(uint32_t)sizeof sink, c, conf_push_TeamInfo};
    const HybridListSink_TeamInfo *out = &sink;
    return conf_done(c, t->team(c->plugin, a1, out));
}

static HybridStatus conf_call_Scoreboard_objectives(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridListSink_ObjectiveInfo sink = {(uint32_t)sizeof sink, c, conf_push_ObjectiveInfo};
    const HybridListSink_ObjectiveInfo *out = &sink;
    return conf_done(c, t->objectives(c->plugin, out));
}

static HybridStatus conf_call_Scoreboard_objective_set(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridText a2;
    a2 = conf_text(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->objective_set(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Scoreboard_objective_set_format(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridText a3;
    a3 = conf_text(c);
    return conf_done(c, t->objective_set_format(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Scoreboard_scores(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridListSink_ScoreInfo sink = {(uint32_t)sizeof sink, c, conf_push_ScoreInfo};
    const HybridListSink_ScoreInfo *out = &sink;
    return conf_done(c, t->scores(c->plugin, a1, out));
}

static HybridStatus conf_call_Scoreboard_holders(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->holders(c->plugin, out));
}

static HybridStatus conf_call_Scoreboard_score_set_locked(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->score_set_locked(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Scoreboard_score_set_display(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridText a3;
    a3 = conf_text(c);
    return conf_done(c, t->score_set_display(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Scoreboard_score_set_format(ConfCall *c, const void *table) {
    const HybridScoreboard *t = (const HybridScoreboard *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridText a4;
    a4 = conf_text(c);
    return conf_done(c, t->score_set_format(c->plugin, a1, a2, a3, a4));
}

static HybridStatus conf_call_BossBars_create(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->create(c->plugin, a1, a2));
}

static HybridStatus conf_call_BossBars_remove(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->remove(c->plugin, a1));
}

static HybridStatus conf_call_BossBars_get(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridBossBarState v; uint8_t canary[CONF_CANARY]; } o;
    HybridBossBarState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->get(c->plugin, a1, out));
}

static HybridStatus conf_call_BossBars_set(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridStr a1;
    a1 = conf_str(c);
    const HybridBossBarState *a2;
    { HybridBossBarState *p3 = (HybridBossBarState *)conf_alloc(c, sizeof *p3);
    conf_fill_BossBarState(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set(c->plugin, a1, a2));
}

static HybridStatus conf_call_BossBars_set_name(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_name(c->plugin, a1, a2));
}

static HybridStatus conf_call_BossBars_show(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->show(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_BossBars_list(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->list(c->plugin, out));
}

static HybridStatus conf_call_BossBars_info(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridListSink_BossBarInfo sink = {(uint32_t)sizeof sink, c, conf_push_BossBarInfo};
    const HybridListSink_BossBarInfo *out = &sink;
    return conf_done(c, t->info(c->plugin, a1, out));
}

static HybridStatus conf_call_BossBars_entity_bar(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_EntityBarInfo sink = {(uint32_t)sizeof sink, c, conf_push_EntityBarInfo};
    const HybridListSink_EntityBarInfo *out = &sink;
    return conf_done(c, t->entity_bar(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_BossBars_set_entity_bar(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridEntityBarState *a2;
    { HybridEntityBarState *p3 = (HybridEntityBarState *)conf_alloc(c, sizeof *p3);
    conf_fill_EntityBarState(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_entity_bar(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_BossBars_set_entity_bar_name(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_entity_bar_name(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_BossBars_show_entity_bar(ConfCall *c, const void *table) {
    const HybridBossBars *t = (const HybridBossBars *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->show_entity_bar(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Server_stats(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { HybridServerStats v; uint8_t canary[CONF_CANARY]; } o;
    HybridServerStats *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->stats(c->plugin, out));
}

static HybridStatus conf_call_Server_set_motd(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridText a1;
    a1 = conf_text(c);
    return conf_done(c, t->set_motd(c->plugin, a1));
}

static HybridStatus conf_call_Server_broadcast(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridText a1;
    a1 = conf_text(c);
    return conf_done(c, t->broadcast(c->plugin, a1));
}

static HybridStatus conf_call_Server_access_set(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    const HybridAccessEntry *a1;
    { HybridAccessEntry *p1 = (HybridAccessEntry *)conf_alloc(c, sizeof *p1);
    conf_fill_AccessEntry(c, &(*p1));
    a1 = p1; }
    HybridBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->access_set(c->plugin, a1, a2));
}

static HybridStatus conf_call_Server_access_get(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridStr a3;
    a3 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->access_get(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Server_access_list(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->access_list(c->plugin, a1, out));
}

static HybridStatus conf_call_Server_tick_state(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->tick_state(c->plugin, out));
}

static HybridStatus conf_call_Server_set_pause_allowed(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridBool a1;
    a1 = conf_bool(c);
    return conf_done(c, t->set_pause_allowed(c->plugin, a1));
}

static HybridStatus conf_call_Server_save_players(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    return conf_done(c, t->save_players(c->plugin));
}

static HybridStatus conf_call_Server_whitelist_enforced(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->whitelist_enforced(c->plugin, out));
}

static HybridStatus conf_call_Server_set_whitelist_enforced(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridBool a1;
    a1 = conf_bool(c);
    return conf_done(c, t->set_whitelist_enforced(c->plugin, a1));
}

static HybridStatus conf_call_Server_spawn_protection(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_protection(c->plugin, out));
}

static HybridStatus conf_call_Server_set_spawn_protection(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_spawn_protection(c->plugin, a1));
}

static HybridStatus conf_call_Server_respawn_world(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { HybridWorldHandle v; uint8_t canary[CONF_CANARY]; } o;
    HybridWorldHandle *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->respawn_world(c->plugin, out));
}

static HybridStatus conf_call_Server_maintenance(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->maintenance(c->plugin, out));
}

static HybridStatus conf_call_Server_set_maintenance(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridBool a1;
    a1 = conf_bool(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->set_maintenance(c->plugin, a1, a2));
}

static HybridStatus conf_call_Server_schedule_restart(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->schedule_restart(c->plugin, a1, a2));
}

static HybridStatus conf_call_Server_cancel_restart(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->cancel_restart(c->plugin, out));
}

static HybridStatus conf_call_Server_start_backup(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    return conf_done(c, t->start_backup(c->plugin));
}

static HybridStatus conf_call_Server_start_pregen(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->start_pregen(c->plugin, a1, a2, a3, a4));
}

static HybridStatus conf_call_Server_cancel_pregen(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->cancel_pregen(c->plugin, a1, out));
}

static HybridStatus conf_call_Server_tick_times(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridListSink_i64 sink = {(uint32_t)sizeof sink, c, conf_push_i64};
    const HybridListSink_i64 *out = &sink;
    return conf_done(c, t->tick_times(c->plugin, out));
}

static HybridStatus conf_call_Server_set_max_players(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_max_players(c->plugin, a1));
}

static HybridStatus conf_call_Server_set_pause_when_empty(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_pause_when_empty(c->plugin, a1));
}

static HybridStatus conf_call_Server_set_respawn_world(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    return conf_done(c, t->set_respawn_world(c->plugin, a1));
}

static HybridStatus conf_call_Server_update_resources(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    return conf_done(c, t->update_resources(c->plugin));
}

static HybridStatus conf_call_Server_next_entity_id(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->next_entity_id(c->plugin, out));
}

static HybridStatus conf_call_Server_frozen_ticks_to_run(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->frozen_ticks_to_run(c->plugin, out));
}

static HybridStatus conf_call_Server_ban_entries(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->ban_entries(c->plugin, a1, out));
}

static HybridStatus conf_call_Server_idle_timeout(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->idle_timeout(c->plugin, out));
}

static HybridStatus conf_call_Server_default_game_mode(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->default_game_mode(c->plugin, out));
}

static HybridStatus conf_call_Server_request_sprint(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->request_sprint(c->plugin, a1, out));
}

static HybridStatus conf_call_Server_save_players_now(ConfCall *c, const void *table) {
    const HybridServer *t = (const HybridServer *)table;
    return conf_done(c, t->save_players_now(conf_ctx(c)));
}

static HybridStatus conf_call_Entities_location(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridLocation v; uint8_t canary[CONF_CANARY]; } o;
    HybridLocation *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->location(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_kind(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridKey v; uint8_t canary[CONF_CANARY]; } o;
    HybridKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->kind(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_teleport(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridLocation *a2;
    { HybridLocation *p3 = (HybridLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->teleport(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_set_velocity(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridVec3 a2;
    a2 = conf_vec3(c);
    return conf_done(c, t->set_velocity(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_spawn(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridSpawnSpec *a2;
    { HybridSpawnSpec *p3 = (HybridSpawnSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_SpawnSpec(c, &(*p3));
    a2 = p3; }
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Entities_remove(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->remove(conf_ctx(c), a1));
}

static HybridStatus conf_call_Entities_near(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridVec3 a2;
    a2 = conf_vec3(c);
    double a3;
    a3 = (double)conf_float(c);
    HybridKey a4;
    a4 = conf_key(c);
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->near(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Entities_in_box(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridAabb a2;
    conf_fill_Aabb(c, &a2);
    HybridKey a3;
    a3 = conf_key(c);
    HybridListSink_EntityInfo sink = {(uint32_t)sizeof sink, c, conf_push_EntityInfo};
    const HybridListSink_EntityInfo *out = &sink;
    return conf_done(c, t->in_box(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Entities_get(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridValue v; uint8_t canary[CONF_CANARY]; } o;
    HybridValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->get(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Entities_set(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const HybridValue *a3;
    { HybridValue *p5 = (HybridValue *)conf_alloc(c, sizeof *p5);
    conf_fill_Value(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Entities_name(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->name(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_set_name(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_name(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_passengers(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->passengers(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_vehicle(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->vehicle(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_mount(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    return conf_done(c, t->mount(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_dismount(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->dismount(conf_ctx(c), a1));
}

static HybridStatus conf_call_Entities_attribute(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    struct { HybridAttributeValue v; uint8_t canary[CONF_CANARY]; } o;
    HybridAttributeValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->attribute(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Entities_set_attribute_base(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->set_attribute_base(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Entities_modifiers(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    HybridListSink_AttributeModifier sink = {(uint32_t)sizeof sink, c, conf_push_AttributeModifier};
    const HybridListSink_AttributeModifier *out = &sink;
    return conf_done(c, t->modifiers(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Entities_add_modifier(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    const HybridAttributeModifier *a3;
    { HybridAttributeModifier *p5 = (HybridAttributeModifier *)conf_alloc(c, sizeof *p5);
    conf_fill_AttributeModifier(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->add_modifier(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Entities_remove_modifier(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->remove_modifier(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Entities_add_effect(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridEffectSpec *a2;
    { HybridEffectSpec *p3 = (HybridEffectSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_EffectSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->add_effect(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_remove_effect(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    return conf_done(c, t->remove_effect(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_nbt(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->nbt(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_merge_nbt(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->merge_nbt(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_data(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridListSink_DataValue sink = {(uint32_t)sizeof sink, c, conf_push_DataValue};
    const HybridListSink_DataValue *out = &sink;
    return conf_done(c, t->data(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Entities_set_data(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    const HybridDataValue *a3;
    { HybridDataValue *p5 = (HybridDataValue *)conf_alloc(c, sizeof *p5);
    conf_fill_DataValue(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set_data(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Entities_remove_data(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->remove_data(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_data_keys(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->data_keys(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_viewers(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->viewers(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_register_attribute(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->register_attribute(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Entities_act(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridActionSpec *a2;
    { HybridActionSpec *p3 = (HybridActionSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ActionSpec(c, &(*p3));
    a2 = p3; }
    struct { HybridValue v; uint8_t canary[CONF_CANARY]; } o;
    HybridValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->act(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Entities_damage(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    float a2;
    a2 = (float)conf_float(c);
    const HybridDamageSpec *a3;
    { HybridDamageSpec *p5 = (HybridDamageSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_DamageSpec(c, &(*p5));
    a3 = p5; }
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->damage(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Entities_act_text(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridActionSpec *a2;
    { HybridActionSpec *p3 = (HybridActionSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ActionSpec(c, &(*p3));
    a2 = p3; }
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->act_text(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Entities_touch_attribute(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    return conf_done(c, t->touch_attribute(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_velocity(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridVec3 v; uint8_t canary[CONF_CANARY]; } o;
    HybridVec3 *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->velocity(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_get_many(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItems_u32 a2;
    { uint32_t *e3 = (uint32_t *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = (uint32_t)conf_uint(c, sizeof(uint32_t));
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    HybridItemsMut_Value a3;
    { HybridValue *e7 = (HybridValue *)conf_alloc(c, 4 * sizeof *e7);
    a3.ptr = e7; a3.len = conf_count(c, 4); }
    return conf_done(c, t->get_many(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Entities_nbt_bytes(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->nbt_bytes(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Entities_merge_nbt_bytes(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->merge_nbt_bytes(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Entities_drop_slot(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridItemStack a3;
    a3 = conf_stack(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const HybridSpawnSpec *a5;
    { HybridSpawnSpec *p9 = (HybridSpawnSpec *)conf_alloc(c, sizeof *p9);
    conf_fill_SpawnSpec(c, &(*p9));
    a5 = p9; }
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->drop_slot(conf_ctx(c), a1, a2, a3, a4, a5, out));
}

static HybridStatus conf_call_Entities_prepare_mob(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridKey a2;
    a2 = conf_key(c);
    HybridVec3 a3;
    a3 = conf_vec3(c);
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prepare_mob(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Entities_spawn_prepared(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const HybridSpawnSpec *a3;
    { HybridSpawnSpec *p5 = (HybridSpawnSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_SpawnSpec(c, &(*p5));
    a3 = p5; }
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_prepared(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Entities_discard_prepared(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->discard_prepared(c->plugin, a1));
}

static HybridStatus conf_call_Entities_prepared_property(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { double v; uint8_t canary[CONF_CANARY]; } o;
    double *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prepared_property(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Entities_set_prepared_property(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->set_prepared_property(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Entities_prepared_attribute(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridKey a2;
    a2 = conf_key(c);
    struct { HybridAttributeValue v; uint8_t canary[CONF_CANARY]; } o;
    HybridAttributeValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prepared_attribute(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Entities_set_prepared_base(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridKey a2;
    a2 = conf_key(c);
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->set_prepared_base(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Entities_prepared_slot(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->prepared_slot(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Entities_set_prepared_slot(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridItemStack a3;
    a3 = conf_stack(c);
    return conf_done(c, t->set_prepared_slot(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Entities_prepared_data(ConfCall *c, const void *table) {
    const HybridEntities *t = (const HybridEntities *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->prepared_data(c->plugin, a1, out));
}

static HybridStatus conf_call_Ai_target(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->target(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Ai_set_target(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    return conf_done(c, t->set_target(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Ai_navigate(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridVec3 a2;
    a2 = conf_vec3(c);
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->navigate(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Ai_move_to(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridVec3 a2;
    a2 = conf_vec3(c);
    double a3;
    a3 = (double)conf_float(c);
    return conf_done(c, t->move_to(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Ai_attack(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->attack(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Ai_add_goal(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridGoalSpec *a2;
    { HybridGoalSpec *p3 = (HybridGoalSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_GoalSpec(c, &(*p3));
    a2 = p3; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add_goal(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Ai_remove_goal(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->remove_goal(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Ai_clear_goals(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->clear_goals(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Ai_spawn_npc(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridNpcSpec *a2;
    { HybridNpcSpec *p3 = (HybridNpcSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_NpcSpec(c, &(*p3));
    a2 = p3; }
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_npc(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Ai_set_npc_profile(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->set_npc_profile(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Ai_add_context_goal(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridContextGoalSpec *a2;
    { HybridContextGoalSpec *p3 = (HybridContextGoalSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ContextGoalSpec(c, &(*p3));
    a2 = p3; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add_context_goal(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Ai_goals(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_GoalInfo sink = {(uint32_t)sizeof sink, c, conf_push_GoalInfo};
    const HybridListSink_GoalInfo *out = &sink;
    return conf_done(c, t->goals(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Ai_remove_vanilla_goals(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridKey a2;
    a2 = conf_key(c);
    return conf_done(c, t->remove_vanilla_goals(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Ai_find_path(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridVec3 a2;
    a2 = conf_vec3(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridListSink_PathPoint sink = {(uint32_t)sizeof sink, c, conf_push_PathPoint};
    const HybridListSink_PathPoint *out = &sink;
    return conf_done(c, t->find_path(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Ai_path(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_PathPoint sink = {(uint32_t)sizeof sink, c, conf_push_PathPoint};
    const HybridListSink_PathPoint *out = &sink;
    return conf_done(c, t->path(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Ai_nav_flags(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->nav_flags(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Ai_set_nav_flags(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_nav_flags(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Ai_look_at(ConfCall *c, const void *table) {
    const HybridAi *t = (const HybridAi *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridVec3 a2;
    a2 = conf_vec3(c);
    float a3;
    a3 = (float)conf_float(c);
    float a4;
    a4 = (float)conf_float(c);
    return conf_done(c, t->look_at(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_Worlds_list(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridListSink_WorldHandle sink = {(uint32_t)sizeof sink, c, conf_push_WorldHandle};
    const HybridListSink_WorldHandle *out = &sink;
    return conf_done(c, t->list(c->plugin, out));
}

static HybridStatus conf_call_Worlds_info(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridListSink_WorldInfo sink = {(uint32_t)sizeof sink, c, conf_push_WorldInfo};
    const HybridListSink_WorldInfo *out = &sink;
    return conf_done(c, t->info(c->plugin, a1, out));
}

static HybridStatus conf_call_Worlds_find(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridWorldHandle v; uint8_t canary[CONF_CANARY]; } o;
    HybridWorldHandle *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->find(c->plugin, a1, out));
}

static HybridStatus conf_call_Worlds_create(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    const HybridWorldCreate *a1;
    { HybridWorldCreate *p1 = (HybridWorldCreate *)conf_alloc(c, sizeof *p1);
    conf_fill_WorldCreate(c, &(*p1));
    a1 = p1; }
    struct { HybridWorldHandle v; uint8_t canary[CONF_CANARY]; } o;
    HybridWorldHandle *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->create(c->plugin, a1, out));
}

static HybridStatus conf_call_Worlds_open(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    const HybridWorldCreate *a1;
    { HybridWorldCreate *p1 = (HybridWorldCreate *)conf_alloc(c, sizeof *p1);
    conf_fill_WorldCreate(c, &(*p1));
    a1 = p1; }
    struct { HybridWorldHandle v; uint8_t canary[CONF_CANARY]; } o;
    HybridWorldHandle *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Worlds_unload(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->unload(c->plugin, a1, a2));
}

static HybridStatus conf_call_Worlds_time(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { int64_t v; uint8_t canary[CONF_CANARY]; } o;
    int64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->time(c->plugin, a1, out));
}

static HybridStatus conf_call_Worlds_set_time(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int64_t a2;
    a2 = (int64_t)conf_int(c, sizeof(int64_t));
    return conf_done(c, t->set_time(c->plugin, a1, a2));
}

static HybridStatus conf_call_Worlds_weather(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { HybridWeatherInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridWeatherInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->weather(c->plugin, a1, out));
}

static HybridStatus conf_call_Worlds_set_weather(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_weather(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Worlds_game_rule(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->game_rule(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Worlds_set_game_rule(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->set_game_rule(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Worlds_spawn(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { HybridLocation v; uint8_t canary[CONF_CANARY]; } o;
    HybridLocation *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Worlds_set_spawn(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridLocation *a2;
    { HybridLocation *p3 = (HybridLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_spawn(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Worlds_border(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { HybridBorderInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridBorderInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->border(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Worlds_set_border(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridBorderInfo *a2;
    { HybridBorderInfo *p3 = (HybridBorderInfo *)conf_alloc(c, sizeof *p3);
    conf_fill_BorderInfo(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_border(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Worlds_explode(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridExplosionSpec *a2;
    { HybridExplosionSpec *p3 = (HybridExplosionSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ExplosionSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->explode(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Worlds_raytrace(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridRaySpec *a2;
    { HybridRaySpec *p3 = (HybridRaySpec *)conf_alloc(c, sizeof *p3);
    conf_fill_RaySpec(c, &(*p3));
    a2 = p3; }
    struct { HybridRayHit v; uint8_t canary[CONF_CANARY]; } o;
    HybridRayHit *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->raytrace(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Worlds_collision_boxes(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridAabb a2;
    conf_fill_Aabb(c, &a2);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridListSink_Aabb sink = {(uint32_t)sizeof sink, c, conf_push_Aabb};
    const HybridListSink_Aabb *out = &sink;
    return conf_done(c, t->collision_boxes(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Worlds_box_check(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridAabb a2;
    conf_fill_Aabb(c, &a2);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->box_check(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Worlds_collide_move(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridMoveQuery *a2;
    { HybridMoveQuery *p3 = (HybridMoveQuery *)conf_alloc(c, sizeof *p3);
    conf_fill_MoveQuery(c, &(*p3));
    a2 = p3; }
    struct { HybridMoveResult v; uint8_t canary[CONF_CANARY]; } o;
    HybridMoveResult *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->collide_move(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Worlds_strike_lightning(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridVec3 a2;
    a2 = conf_vec3(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridUuid v; uint8_t canary[CONF_CANARY]; } o;
    HybridUuid *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->strike_lightning(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Worlds_game_time(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { int64_t v; uint8_t canary[CONF_CANARY]; } o;
    int64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->game_time(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Worlds_sky_darken(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->sky_darken(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Worlds_view_distance(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->view_distance(c->plugin, a1, out));
}

static HybridStatus conf_call_Worlds_set_view_distance(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_view_distance(c->plugin, a1, a2));
}

static HybridStatus conf_call_Worlds_simulation_distance(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->simulation_distance(c->plugin, a1, out));
}

static HybridStatus conf_call_Worlds_set_simulation_distance(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_simulation_distance(c->plugin, a1, a2));
}

static HybridStatus conf_call_Worlds_place_feature(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridFeatureSpec *a2;
    { HybridFeatureSpec *p3 = (HybridFeatureSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_FeatureSpec(c, &(*p3));
    a2 = p3; }
    HybridListSink_FeatureBlock sink = {(uint32_t)sizeof sink, c, conf_push_FeatureBlock};
    const HybridListSink_FeatureBlock *out = &sink;
    return conf_done(c, t->place_feature(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Worlds_spawn_limit(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_limit(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Worlds_set_spawn_limit(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_spawn_limit(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Worlds_ticks_per_spawn(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->ticks_per_spawn(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Worlds_set_ticks_per_spawn(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_ticks_per_spawn(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Worlds_spawn_flags(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->spawn_flags(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Worlds_set_spawn_flags(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_spawn_flags(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Worlds_bonus_chest(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->bonus_chest(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Worlds_game_event(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridKey a2;
    a2 = conf_key(c);
    HybridVec3 a3;
    a3 = conf_vec3(c);
    HybridUuid a4;
    a4 = conf_uuid(c);
    return conf_done(c, t->game_event(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_Worlds_locate_structure(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridStr a3;
    a3 = conf_str(c);
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBool a5;
    a5 = conf_bool(c);
    struct { HybridStructureHit v; uint8_t canary[CONF_CANARY]; } o;
    HybridStructureHit *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->locate_structure(conf_ctx(c), a1, a2, a3, a4, a5, out));
}

static HybridStatus conf_call_Worlds_dragon_fight(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { HybridDragonFightInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridDragonFightInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->dragon_fight(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Worlds_dragon_fight_act(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int64_t a3;
    a3 = (int64_t)conf_int(c, sizeof(int64_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->dragon_fight_act(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Worlds_locate_biome(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridBiomeSearch *a2;
    { HybridBiomeSearch *p3 = (HybridBiomeSearch *)conf_alloc(c, sizeof *p3);
    conf_fill_BiomeSearch(c, &(*p3));
    a2 = p3; }
    struct { HybridBiomeHit v; uint8_t canary[CONF_CANARY]; } o;
    HybridBiomeHit *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->locate_biome(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Worlds_prop(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridValue v; uint8_t canary[CONF_CANARY]; } o;
    HybridValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prop(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Worlds_set_prop(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const HybridValue *a3;
    { HybridValue *p5 = (HybridValue *)conf_alloc(c, sizeof *p5);
    conf_fill_Value(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set_prop(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Worlds_lightning_target(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridBool a3;
    a3 = conf_bool(c);
    struct { HybridValue v; uint8_t canary[CONF_CANARY]; } o;
    HybridValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->lightning_target(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Worlds_plugin_data(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->plugin_data(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Worlds_set_plugin_data(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBytes a5;
    a5 = conf_bytes(c);
    return conf_done(c, t->set_plugin_data(conf_ctx(c), a1, a2, a3, a4, a5));
}

static HybridStatus conf_call_Worlds_respawn_position(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridLocation *a2;
    { HybridLocation *p3 = (HybridLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    HybridBool a3;
    a3 = conf_bool(c);
    struct { HybridLocation v; uint8_t canary[CONF_CANARY]; } o;
    HybridLocation *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->respawn_position(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Worlds_poi(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridListSink_PoiHit sink = {(uint32_t)sizeof sink, c, conf_push_PoiHit};
    const HybridListSink_PoiHit *out = &sink;
    return conf_done(c, t->poi(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Worlds_clock(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridKey a2;
    a2 = conf_key(c);
    struct { HybridClockInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridClockInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->clock(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Worlds_set_clock(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridKey a2;
    a2 = conf_key(c);
    const HybridClockInfo *a3;
    { HybridClockInfo *p5 = (HybridClockInfo *)conf_alloc(c, sizeof *p5);
    conf_fill_ClockInfo(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set_clock(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Worlds_structure_at(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridStr a3;
    a3 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->structure_at(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Worlds_particles(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridParticleSpec *a2;
    { HybridParticleSpec *p3 = (HybridParticleSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ParticleSpec(c, &(*p3));
    a2 = p3; }
    const HybridBroadcast *a3;
    { HybridBroadcast *p7 = (HybridBroadcast *)conf_alloc(c, sizeof *p7);
    conf_fill_Broadcast(c, &(*p7));
    a3 = p7; }
    return conf_done(c, t->particles(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Worlds_play_sound(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridSoundSpec *a2;
    { HybridSoundSpec *p3 = (HybridSoundSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_SoundSpec(c, &(*p3));
    a2 = p3; }
    const HybridBroadcast *a3;
    { HybridBroadcast *p7 = (HybridBroadcast *)conf_alloc(c, sizeof *p7);
    conf_fill_Broadcast(c, &(*p7));
    a3 = p7; }
    return conf_done(c, t->play_sound(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Worlds_plan_feature(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    const HybridFeatureSpec *a1;
    { HybridFeatureSpec *p1 = (HybridFeatureSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_FeatureSpec(c, &(*p1));
    a1 = p1; }
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridItems_u32 a3;
    { uint32_t *e7 = (uint32_t *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = (uint32_t)conf_uint(c, sizeof(uint32_t));
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    HybridListSink_FeatureBlock sink = {(uint32_t)sizeof sink, c, conf_push_FeatureBlock};
    const HybridListSink_FeatureBlock *out = &sink;
    return conf_done(c, t->plan_feature(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Worlds_save_now(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->save_now(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Worlds_unload_now(ConfCall *c, const void *table) {
    const HybridWorlds *t = (const HybridWorlds *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->unload_now(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Blocks_parse_state(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridBlockState v; uint8_t canary[CONF_CANARY]; } o;
    HybridBlockState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->parse_state(c->plugin, a1, out));
}

static HybridStatus conf_call_Blocks_state_text(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridBlockState a1;
    a1 = conf_state(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->state_text(c->plugin, a1, out));
}

static HybridStatus conf_call_Blocks_state_type(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridBlockState a1;
    a1 = conf_state(c);
    struct { HybridKey v; uint8_t canary[CONF_CANARY]; } o;
    HybridKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->state_type(c->plugin, a1, out));
}

static HybridStatus conf_call_Blocks_get(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    struct { HybridBlockState v; uint8_t canary[CONF_CANARY]; } o;
    HybridBlockState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->get(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_set(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridBlockState a3;
    a3 = conf_state(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->set(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Blocks_get_box(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockBox a2;
    conf_fill_BlockBox(c, &a2);
    HybridItemsMut_BlockState a3;
    { HybridBlockState *e5 = (HybridBlockState *)conf_alloc(c, 4 * sizeof *e5);
    a3.ptr = e5; a3.len = conf_count(c, 4); }
    return conf_done(c, t->get_box(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Blocks_set_box(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockBox a2;
    conf_fill_BlockBox(c, &a2);
    HybridItems_BlockState a3;
    { HybridBlockState *e5 = (HybridBlockState *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_state(c);
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->set_box(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Blocks_entity_nbt(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->entity_nbt(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_merge_entity_nbt(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->merge_entity_nbt(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Blocks_biome(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    struct { HybridKey v; uint8_t canary[CONF_CANARY]; } o;
    HybridKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->biome(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_set_biome(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockBox a2;
    conf_fill_BlockBox(c, &a2);
    HybridKey a3;
    a3 = conf_key(c);
    return conf_done(c, t->set_biome(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Blocks_light(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    struct { HybridLight v; uint8_t canary[CONF_CANARY]; } o;
    HybridLight *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->light(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_destroy(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridItemStack a3;
    a3 = conf_stack(c);
    HybridUuid a4;
    a4 = conf_uuid(c);
    uint32_t a5;
    a5 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->destroy(conf_ctx(c), a1, a2, a3, a4, a5, out));
}

static HybridStatus conf_call_Blocks_drops(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridItemStack a3;
    a3 = conf_stack(c);
    HybridUuid a4;
    a4 = conf_uuid(c);
    HybridListSink_ItemStack sink = {(uint32_t)sizeof sink, c, conf_push_ItemStack};
    const HybridListSink_ItemStack *out = &sink;
    return conf_done(c, t->drops(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Blocks_signal(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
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

static HybridStatus conf_call_Blocks_bone_meal(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->bone_meal(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Blocks_tick_block(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->tick_block(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Blocks_can_survive(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridBlockState a3;
    a3 = conf_state(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->can_survive(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Blocks_ring_bell(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridUuid a3;
    a3 = conf_uuid(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->ring_bell(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Blocks_bell(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    struct { HybridBellState v; uint8_t canary[CONF_CANARY]; } o;
    HybridBellState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->bell(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_release_bees(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->release_bees(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_add_bee(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridUuid a3;
    a3 = conf_uuid(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add_bee(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Blocks_face_sturdy(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridBlockState a1;
    a1 = conf_state(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->face_sturdy(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Blocks_state_shape(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridBlockState a1;
    a1 = conf_state(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridListSink_Aabb sink = {(uint32_t)sizeof sink, c, conf_push_Aabb};
    const HybridListSink_Aabb *out = &sink;
    return conf_done(c, t->state_shape(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Blocks_dispense(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->dispense(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_stop_jukebox(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->stop_jukebox(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_destroy_progress(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridUuid a3;
    a3 = conf_uuid(c);
    struct { float v; uint8_t canary[CONF_CANARY]; } o;
    float *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->destroy_progress(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Blocks_is_suffocating(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->is_suffocating(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_prop(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridValue v; uint8_t canary[CONF_CANARY]; } o;
    HybridValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->prop(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Blocks_set_prop(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const HybridValue *a4;
    { HybridValue *p7 = (HybridValue *)conf_alloc(c, sizeof *p7);
    conf_fill_Value(c, &(*p7));
    a4 = p7; }
    return conf_done(c, t->set_prop(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_Blocks_act(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    const HybridBlockActionSpec *a3;
    { HybridBlockActionSpec *p5 = (HybridBlockActionSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_BlockActionSpec(c, &(*p5));
    a3 = p5; }
    struct { HybridValue v; uint8_t canary[CONF_CANARY]; } o;
    HybridValue *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->act(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Blocks_read_key(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { HybridReadKey v; uint8_t canary[CONF_CANARY]; } o;
    HybridReadKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->read_key(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Blocks_heights(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridItemsMut_i32 a5;
    { int32_t *e9 = (int32_t *)conf_alloc(c, 4 * sizeof *e9);
    a5.ptr = e9; a5.len = conf_count(c, 4); }
    return conf_done(c, t->heights(conf_ctx(c), a1, a2, a3, a4, a5));
}

static HybridStatus conf_call_Blocks_data(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridStr a3;
    a3 = conf_str(c);
    HybridListSink_DataValue sink = {(uint32_t)sizeof sink, c, conf_push_DataValue};
    const HybridListSink_DataValue *out = &sink;
    return conf_done(c, t->data(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Blocks_set_data(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridStr a3;
    a3 = conf_str(c);
    const HybridDataValue *a4;
    { HybridDataValue *p7 = (HybridDataValue *)conf_alloc(c, sizeof *p7);
    conf_fill_DataValue(c, &(*p7));
    a4 = p7; }
    return conf_done(c, t->set_data(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_Blocks_remove_data(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->remove_data(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Blocks_data_keys(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->data_keys(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_entity_nbt_bytes(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->entity_nbt_bytes(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Blocks_merge_entity_nbt_bytes(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->merge_entity_nbt_bytes(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Blocks_update_state(ConfCall *c, const void *table) {
    const HybridBlocks *t = (const HybridBlocks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    const HybridBlockUpdate *a3;
    { HybridBlockUpdate *p5 = (HybridBlockUpdate *)conf_alloc(c, sizeof *p5);
    conf_fill_BlockUpdate(c, &(*p5));
    a3 = p5; }
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->update_state(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Chunks_state(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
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

static HybridStatus conf_call_Chunks_load(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->load(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Chunks_set_force_loaded(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBool a4;
    a4 = conf_bool(c);
    return conf_done(c, t->set_force_loaded(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_Chunks_set_ticket(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBool a4;
    a4 = conf_bool(c);
    return conf_done(c, t->set_ticket(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_Chunks_capture(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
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

static HybridStatus conf_call_Chunks_capture_nbt(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->capture_nbt(c->plugin, a1, out));
}

static HybridStatus conf_call_Chunks_read(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridChunkData *a2;
    { HybridChunkData *p3 = (HybridChunkData *)conf_alloc(c, sizeof *p3);
    conf_fill_ChunkData(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->read(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Chunks_write(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridChunkData *a2;
    { HybridChunkData *p3 = (HybridChunkData *)conf_alloc(c, sizeof *p3);
    conf_fill_ChunkData(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->write(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Chunks_read_queued(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridChunkData *a2;
    { HybridChunkData *p3 = (HybridChunkData *)conf_alloc(c, sizeof *p3);
    conf_fill_ChunkData(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->read_queued(c->plugin, a1, a2));
}

static HybridStatus conf_call_Chunks_write_queued(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridChunkData *a2;
    { HybridChunkData *p3 = (HybridChunkData *)conf_alloc(c, sizeof *p3);
    conf_fill_ChunkData(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->write_queued(c->plugin, a1, a2));
}

static HybridStatus conf_call_Chunks_request(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    const HybridChunkRequestSpec *a5;
    { HybridChunkRequestSpec *p9 = (HybridChunkRequestSpec *)conf_alloc(c, sizeof *p9);
    conf_fill_ChunkRequestSpec(c, &(*p9));
    a5 = p9; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->request(c->plugin, a1, a2, a3, a4, a5, out));
}

static HybridStatus conf_call_Chunks_unload(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBool a4;
    a4 = conf_bool(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->unload(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Chunks_is_force_loaded(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->is_force_loaded(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Chunks_force_loaded(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridListSink_i64 sink = {(uint32_t)sizeof sink, c, conf_push_i64};
    const HybridListSink_i64 *out = &sink;
    return conf_done(c, t->force_loaded(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Chunks_refresh(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->refresh(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Chunks_structures(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridListSink_StructureRef sink = {(uint32_t)sizeof sink, c, conf_push_StructureRef};
    const HybridListSink_StructureRef *out = &sink;
    return conf_done(c, t->structures(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Chunks_set_inhabited_time(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int64_t a4;
    a4 = (int64_t)conf_int(c, sizeof(int64_t));
    return conf_done(c, t->set_inhabited_time(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_Chunks_light(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->light(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Chunks_loaded(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridListSink_i64 sink = {(uint32_t)sizeof sink, c, conf_push_i64};
    const HybridListSink_i64 *out = &sink;
    return conf_done(c, t->loaded(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Chunks_capture_queued(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridItems_i64 a2;
    { int64_t *e3 = (int64_t *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = (int64_t)conf_int(c, sizeof(int64_t));
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    HybridItemsMut_u64 a3;
    { uint64_t *e7 = (uint64_t *)conf_alloc(c, 4 * sizeof *e7);
    a3.ptr = e7; a3.len = conf_count(c, 4); }
    return conf_done(c, t->capture_queued(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Chunks_release_capture(ConfCall *c, const void *table) {
    const HybridChunks *t = (const HybridChunks *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release_capture(c->plugin, a1));
}

static HybridStatus conf_call_Items_create(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridKey a1;
    a1 = conf_key(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->create(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Items_from_snbt(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->from_snbt(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_to_snbt(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->to_snbt(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_from_nbt(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridBytes a1;
    a1 = conf_bytes(c);
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->from_nbt(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_to_nbt(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->to_nbt(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_copy(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->copy(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_release(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    return conf_done(c, t->release(c->plugin, a1));
}

static HybridStatus conf_call_Items_kind(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    struct { HybridKey v; uint8_t canary[CONF_CANARY]; } o;
    HybridKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->kind(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_count(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->count(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_set_count(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_count(c->plugin, a1, a2));
}

static HybridStatus conf_call_Items_same(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridItemStack a2;
    a2 = conf_stack(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->same(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Items_component(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->component(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Items_set_component(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->set_component(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Items_data(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridListSink_DataValue sink = {(uint32_t)sizeof sink, c, conf_push_DataValue};
    const HybridListSink_DataValue *out = &sink;
    return conf_done(c, t->data(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Items_set_data(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridStr a2;
    a2 = conf_str(c);
    const HybridDataValue *a3;
    { HybridDataValue *p5 = (HybridDataValue *)conf_alloc(c, sizeof *p5);
    conf_fill_DataValue(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->set_data(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Items_remove_data(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->remove_data(c->plugin, a1, a2));
}

static HybridStatus conf_call_Items_data_keys(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->data_keys(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_enchant_with_levels(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBool a3;
    a3 = conf_bool(c);
    int64_t a4;
    a4 = (int64_t)conf_int(c, sizeof(int64_t));
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->enchant_with_levels(c->plugin, a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Items_damage_item(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBool a3;
    a3 = conf_bool(c);
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->damage_item(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Items_fuel_ticks(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->fuel_ticks(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_components(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->components(c->plugin, a1, out));
}

static HybridStatus conf_call_Items_set_components(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->set_components(c->plugin, a1, a2));
}

static HybridStatus conf_call_Items_reset_component(ConfCall *c, const void *table) {
    const HybridItems *t = (const HybridItems *)table;
    HybridItemStack a1;
    a1 = conf_stack(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->reset_component(c->plugin, a1, a2));
}

static HybridStatus conf_call_Inventories_slot(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->slot(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Inventories_set_slot(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridItemStack a3;
    a3 = conf_stack(c);
    return conf_done(c, t->set_slot(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Inventories_give(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItemStack a2;
    a2 = conf_stack(c);
    return conf_done(c, t->give(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Inventories_open_menu(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridMenuSpec *a2;
    { HybridMenuSpec *p3 = (HybridMenuSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_MenuSpec(c, &(*p3));
    a2 = p3; }
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open_menu(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Inventories_menu_slot(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->menu_slot(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Inventories_set_menu_slot(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridItemStack a3;
    a3 = conf_stack(c);
    return conf_done(c, t->set_menu_slot(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Inventories_close_menu(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->close_menu(conf_ctx(c), a1));
}

static HybridStatus conf_call_Inventories_create_container(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->create_container(c->plugin, a1, out));
}

static HybridStatus conf_call_Inventories_release_container(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release_container(c->plugin, a1));
}

static HybridStatus conf_call_Inventories_container_slot(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->container_slot(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Inventories_set_container_slot(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridItemStack a3;
    a3 = conf_stack(c);
    return conf_done(c, t->set_container_slot(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Inventories_container_version(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->container_version(c->plugin, a1, out));
}

static HybridStatus conf_call_Inventories_set_menu_title(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridText a2;
    a2 = conf_text(c);
    return conf_done(c, t->set_menu_title(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Inventories_menu_cursor(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridItemStack v; uint8_t canary[CONF_CANARY]; } o;
    HybridItemStack *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_STACK);
    return conf_done(c, t->menu_cursor(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Inventories_set_menu_cursor(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItemStack a2;
    a2 = conf_stack(c);
    return conf_done(c, t->set_menu_cursor(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Inventories_menu_data(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->menu_data(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Inventories_set_menu_data(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->set_menu_data(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Inventories_anvil_text(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->anvil_text(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Inventories_anvil(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridAnvilState v; uint8_t canary[CONF_CANARY]; } o;
    HybridAnvilState *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->anvil(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Inventories_set_anvil(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridAnvilState *a2;
    { HybridAnvilState *p3 = (HybridAnvilState *)conf_alloc(c, sizeof *p3);
    conf_fill_AnvilState(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_anvil(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_Inventories_menu_recipe(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridKey v; uint8_t canary[CONF_CANARY]; } o;
    HybridKey *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->menu_recipe(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Inventories_merchant(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridMerchantMenuInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridMerchantMenuInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->merchant(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Inventories_menu_offers(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->menu_offers(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Inventories_broadcast_changes(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->broadcast_changes(conf_ctx(c), a1));
}

static HybridStatus conf_call_Inventories_move_slot(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    uint32_t a4;
    a4 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->move_slot(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Inventories_swap_slots(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->swap_slots(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Inventories_take_into(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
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

static HybridStatus conf_call_Inventories_holder_size(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    const HybridHolder *a1;
    { HybridHolder *p1 = (HybridHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->holder_size(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Inventories_slots(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    const HybridHolder *a1;
    { HybridHolder *p1 = (HybridHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridItemsMut_ItemStack a3;
    { HybridItemStack *e7 = (HybridItemStack *)conf_alloc(c, 4 * sizeof *e7);
    a3.ptr = e7; a3.len = conf_count(c, 4); }
    return conf_done(c, t->slots(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Inventories_set_slots(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    const HybridHolder *a1;
    { HybridHolder *p1 = (HybridHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridItems_ItemStack a3;
    { HybridItemStack *e7 = (HybridItemStack *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = conf_stack(c);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->set_slots(conf_ctx(c), a1, a2, a3));
}

static HybridStatus conf_call_Inventories_offers(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    const HybridHolder *a1;
    { HybridHolder *p1 = (HybridHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    HybridListSink_MerchantOffer sink = {(uint32_t)sizeof sink, c, conf_push_MerchantOffer};
    const HybridListSink_MerchantOffer *out = &sink;
    return conf_done(c, t->offers(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Inventories_set_offers(ConfCall *c, const void *table) {
    const HybridInventories *t = (const HybridInventories *)table;
    const HybridHolder *a1;
    { HybridHolder *p1 = (HybridHolder *)conf_alloc(c, sizeof *p1);
    conf_fill_Holder(c, &(*p1));
    a1 = p1; }
    HybridItems_MerchantOffer a2;
    { HybridMerchantOffer *e5 = (HybridMerchantOffer *)conf_alloc(c, 1 * sizeof *e5);
    conf_fill_MerchantOffer(c, &e5[0]);
    a2.ptr = e5; a2.len = conf_count(c, 1); }
    return conf_done(c, t->set_offers(conf_ctx(c), a1, a2));
}

static HybridStatus conf_call_MenuTargets_identity(ConfCall *c, const void *table) {
    const HybridMenuTargets *t = (const HybridMenuTargets *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->identity(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_MenuTargets_open_target(ConfCall *c, const void *table) {
    const HybridMenuTargets *t = (const HybridMenuTargets *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridMenuTarget *a2;
    { HybridMenuTarget *p3 = (HybridMenuTarget *)conf_alloc(c, sizeof *p3);
    conf_fill_MenuTarget(c, &(*p3));
    a2 = p3; }
    HybridStr a3;
    a3 = conf_str(c);
    HybridText a4;
    a4 = conf_text(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open_target(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_MenuTargets_close_target(ConfCall *c, const void *table) {
    const HybridMenuTargets *t = (const HybridMenuTargets *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->close_target(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_MenuTargets_open_remote(ConfCall *c, const void *table) {
    const HybridMenuTargets *t = (const HybridMenuTargets *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridMenuTarget *a2;
    { HybridMenuTarget *p3 = (HybridMenuTarget *)conf_alloc(c, sizeof *p3);
    conf_fill_MenuTarget(c, &(*p3));
    a2 = p3; }
    HybridStr a3;
    a3 = conf_str(c);
    HybridText a4;
    a4 = conf_text(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->open_remote(conf_ctx(c), a1, a2, a3, a4, out));
}

static HybridStatus conf_call_MenuTargets_close_remote(ConfCall *c, const void *table) {
    const HybridMenuTargets *t = (const HybridMenuTargets *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->close_remote(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_MenuStorage_track(ConfCall *c, const void *table) {
    const HybridMenuStorage *t = (const HybridMenuStorage *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->track(c->plugin, a1));
}

static HybridStatus conf_call_MenuStorage_deposits(ConfCall *c, const void *table) {
    const HybridMenuStorage *t = (const HybridMenuStorage *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->deposits(c->plugin, a1, out));
}

static HybridStatus conf_call_MenuStorage_attach(ConfCall *c, const void *table) {
    const HybridMenuStorage *t = (const HybridMenuStorage *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint64_t a3;
    a3 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint64_t a4;
    a4 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->attach(conf_ctx(c), a1, a2, a3, a4));
}

static HybridStatus conf_call_MenuStorage_restore(ConfCall *c, const void *table) {
    const HybridMenuStorage *t = (const HybridMenuStorage *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItemStack a2;
    a2 = conf_stack(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->restore(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_MenuStorage_restore_saved(ConfCall *c, const void *table) {
    const HybridMenuStorage *t = (const HybridMenuStorage *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItemStack a2;
    a2 = conf_stack(c);
    HybridUuid a3;
    a3 = conf_uuid(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->restore_saved(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Recipes_list(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->list(c->plugin, out));
}

static HybridStatus conf_call_Recipes_info(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridListSink_Recipe sink = {(uint32_t)sizeof sink, c, conf_push_Recipe};
    const HybridListSink_Recipe *out = &sink;
    return conf_done(c, t->info(c->plugin, a1, out));
}

static HybridStatus conf_call_Recipes_add(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    const HybridRecipe *a1;
    { HybridRecipe *p1 = (HybridRecipe *)conf_alloc(c, sizeof *p1);
    conf_fill_Recipe(c, &(*p1));
    a1 = p1; }
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add(c->plugin, a1, out));
}

static HybridStatus conf_call_Recipes_remove(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->remove(c->plugin, a1, out));
}

static HybridStatus conf_call_Recipes_discover(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridBool a3;
    a3 = conf_bool(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->discover(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Recipes_discovered(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->discovered(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Recipes_clear(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    return conf_done(c, t->clear(c->plugin));
}

static HybridStatus conf_call_Recipes_craft(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridItems_ItemStack a2;
    { HybridItemStack *e3 = (HybridItemStack *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_stack(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    HybridListSink_ItemStack sink = {(uint32_t)sizeof sink, c, conf_push_ItemStack};
    const HybridListSink_ItemStack *out = &sink;
    return conf_done(c, t->craft(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Recipes_craft_recipe(ConfCall *c, const void *table) {
    const HybridRecipes *t = (const HybridRecipes *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridItems_ItemStack a2;
    { HybridItemStack *e3 = (HybridItemStack *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_stack(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->craft_recipe(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Advancements_list(ConfCall *c, const void *table) {
    const HybridAdvancements *t = (const HybridAdvancements *)table;
    HybridListSink_Str sink = {(uint32_t)sizeof sink, c, conf_push_Str};
    const HybridListSink_Str *out = &sink;
    return conf_done(c, t->list(c->plugin, out));
}

static HybridStatus conf_call_Advancements_info(ConfCall *c, const void *table) {
    const HybridAdvancements *t = (const HybridAdvancements *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridListSink_AdvancementInfo sink = {(uint32_t)sizeof sink, c, conf_push_AdvancementInfo};
    const HybridListSink_AdvancementInfo *out = &sink;
    return conf_done(c, t->info(c->plugin, a1, out));
}

static HybridStatus conf_call_Advancements_progress(ConfCall *c, const void *table) {
    const HybridAdvancements *t = (const HybridAdvancements *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridListSink_CriterionProgress sink = {(uint32_t)sizeof sink, c, conf_push_CriterionProgress};
    const HybridListSink_CriterionProgress *out = &sink;
    return conf_done(c, t->progress(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Advancements_load(ConfCall *c, const void *table) {
    const HybridAdvancements *t = (const HybridAdvancements *)table;
    HybridStr a1;
    a1 = conf_str(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->load(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Advancements_remove(ConfCall *c, const void *table) {
    const HybridAdvancements *t = (const HybridAdvancements *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->remove(c->plugin, a1, out));
}

static HybridStatus conf_call_Advancements_toast(ConfCall *c, const void *table) {
    const HybridAdvancements *t = (const HybridAdvancements *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridToastSpec *a2;
    { HybridToastSpec *p3 = (HybridToastSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ToastSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->toast(c->plugin, a1, a2));
}

static HybridStatus conf_call_Scheduler_schedule(ConfCall *c, const void *table) {
    const HybridScheduler *t = (const HybridScheduler *)table;
    const HybridTaskSpec *a1;
    { HybridTaskSpec *p1 = (HybridTaskSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_TaskSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->schedule(c->plugin, a1, out));
}

static HybridStatus conf_call_Scheduler_cancel(ConfCall *c, const void *table) {
    const HybridScheduler *t = (const HybridScheduler *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->cancel(c->plugin, a1));
}

static HybridStatus conf_call_Scheduler_current(ConfCall *c, const void *table) {
    const HybridScheduler *t = (const HybridScheduler *)table;
    struct { HybridOwner v; uint8_t canary[CONF_CANARY]; } o;
    HybridOwner *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->current(conf_ctx(c), out));
}

static HybridStatus conf_call_Scheduler_of_entity(ConfCall *c, const void *table) {
    const HybridScheduler *t = (const HybridScheduler *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { HybridOwner v; uint8_t canary[CONF_CANARY]; } o;
    HybridOwner *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->of_entity(c->plugin, a1, out));
}

static HybridStatus conf_call_Network_subscribe(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    const HybridPacketSpec *a1;
    { HybridPacketSpec *p1 = (HybridPacketSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_PacketSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->subscribe(c->plugin, a1, out));
}

static HybridStatus conf_call_Network_unsubscribe(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->unsubscribe(c->plugin, a1));
}

static HybridStatus conf_call_Network_packet_id(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridStr a3;
    a3 = conf_str(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->packet_id(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Network_packet_name(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->packet_name(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Network_protocol_version(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->protocol_version(c->plugin, out));
}

static HybridStatus conf_call_Network_send(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBytes a2;
    a2 = conf_bytes(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->send(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Network_receive(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBytes a2;
    a2 = conf_bytes(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->receive(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Network_register_channel(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->register_channel(c->plugin, a1));
}

static HybridStatus conf_call_Network_send_plugin_message(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->send_plugin_message(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Network_subscribe_transactions(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    const HybridTransactionSpec *a1;
    { HybridTransactionSpec *p1 = (HybridTransactionSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_TransactionSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->subscribe_transactions(c->plugin, a1, out));
}

static HybridStatus conf_call_Network_unsubscribe_transactions(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->unsubscribe_transactions(c->plugin, a1));
}

static HybridStatus conf_call_Network_send_transaction(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->send_transaction(c->plugin, a1, out));
}

static HybridStatus conf_call_Network_send_connection(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridBytes a2;
    a2 = conf_bytes(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->send_connection(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Network_receive_connection(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridBytes a2;
    a2 = conf_bytes(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->receive_connection(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Network_hold_configuration(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->hold_configuration(c->plugin, a1));
}

static HybridStatus conf_call_Network_release_configuration(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release_configuration(c->plugin, a1));
}

static HybridStatus conf_call_Network_reconfigure(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    return conf_done(c, t->reconfigure(c->plugin, a1));
}

static HybridStatus conf_call_Network_set_login_profile(ConfCall *c, const void *table) {
    const HybridNetwork *t = (const HybridNetwork *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridStr a3;
    a3 = conf_str(c);
    HybridStr a4;
    a4 = conf_str(c);
    return conf_done(c, t->set_login_profile(c->plugin, a1, a2, a3, a4));
}

static HybridStatus conf_call_Slots_generator(ConfCall *c, const void *table) {
    const HybridSlots *t = (const HybridSlots *)table;
    const HybridGeneratorSpec *a1;
    { HybridGeneratorSpec *p1 = (HybridGeneratorSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_GeneratorSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->generator(c->plugin, a1));
}

static HybridStatus conf_call_Slots_populator(ConfCall *c, const void *table) {
    const HybridSlots *t = (const HybridSlots *)table;
    const HybridPopulatorSpec *a1;
    { HybridPopulatorSpec *p1 = (HybridPopulatorSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_PopulatorSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->populator(c->plugin, a1));
}

static HybridStatus conf_call_Slots_permissions(ConfCall *c, const void *table) {
    const HybridSlots *t = (const HybridSlots *)table;
    HybridPermissionFn a1;
    a1 = conf_cb_PermissionFn;
    const void *a2;
    a2 = conf_user(c);
    return conf_done(c, t->permissions(c->plugin, a1, a2));
}

static HybridStatus conf_call_Slots_player_data(ConfCall *c, const void *table) {
    const HybridSlots *t = (const HybridSlots *)table;
    const HybridPlayerDataSpec *a1;
    { HybridPlayerDataSpec *p1 = (HybridPlayerDataSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_PlayerDataSpec(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->player_data(c->plugin, a1));
}

static HybridStatus conf_call_Slots_permissions_with_location(ConfCall *c, const void *table) {
    const HybridSlots *t = (const HybridSlots *)table;
    HybridPermissionWithLocationFn a1;
    a1 = conf_cb_PermissionWithLocationFn;
    const void *a2;
    a2 = conf_user(c);
    return conf_done(c, t->permissions_with_location(c->plugin, a1, a2));
}

static HybridStatus conf_call_Hosting_set_hosted(ConfCall *c, const void *table) {
    const HybridHosting *t = (const HybridHosting *)table;
    HybridItems_HostedPlugin a1;
    { HybridHostedPlugin *e1 = (HybridHostedPlugin *)conf_alloc(c, 1 * sizeof *e1);
    conf_fill_HostedPlugin(c, &e1[0]);
    a1.ptr = e1; a1.len = conf_count(c, 1); }
    return conf_done(c, t->set_hosted(c->plugin, a1));
}

static HybridStatus conf_call_Hosting_vanilla_server_jar(ConfCall *c, const void *table) {
    const HybridHosting *t = (const HybridHosting *)table;
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->vanilla_server_jar(c->plugin, out));
}

static HybridStatus conf_call_Hosting_reserve_entity_ids(ConfCall *c, const void *table) {
    const HybridHosting *t = (const HybridHosting *)table;
    uint32_t a1;
    a1 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->reserve_entity_ids(c->plugin, a1, out));
}

static HybridStatus conf_call_Hosting_add_child(ConfCall *c, const void *table) {
    const HybridHosting *t = (const HybridHosting *)table;
    const HybridChildPlugin *a1;
    { HybridChildPlugin *p1 = (HybridChildPlugin *)conf_alloc(c, sizeof *p1);
    conf_fill_ChildPlugin(c, &(*p1));
    a1 = p1; }
    struct { HybridPluginId v; uint8_t canary[CONF_CANARY]; } o;
    HybridPluginId *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->add_child(c->plugin, a1, out));
}

static HybridStatus conf_call_Hosting_remove_child(ConfCall *c, const void *table) {
    const HybridHosting *t = (const HybridHosting *)table;
    HybridPluginId a1;
    a1 = conf_plugin(c);
    return conf_done(c, t->remove_child(c->plugin, a1));
}

static HybridStatus conf_call_Hosting_set_child_state(ConfCall *c, const void *table) {
    const HybridHosting *t = (const HybridHosting *)table;
    HybridPluginId a1;
    a1 = conf_plugin(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->set_child_state(c->plugin, a1, a2));
}

static HybridStatus conf_call_Hosting_set_hang_report(ConfCall *c, const void *table) {
    const HybridHosting *t = (const HybridHosting *)table;
    const HybridHangReport *a1;
    { HybridHangReport *p1 = (HybridHangReport *)conf_alloc(c, sizeof *p1);
    conf_fill_HangReport(c, &(*p1));
    a1 = conf_opt(c, p1); }
    return conf_done(c, t->set_hang_report(c->plugin, a1));
}

static HybridStatus conf_call_Bedrock_player(ConfCall *c, const void *table) {
    const HybridBedrock *t = (const HybridBedrock *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridListSink_BedrockPlayer sink = {(uint32_t)sizeof sink, c, conf_push_BedrockPlayer};
    const HybridListSink_BedrockPlayer *out = &sink;
    return conf_done(c, t->player(c->plugin, a1, out));
}

static HybridStatus conf_call_Bedrock_send_form(ConfCall *c, const void *table) {
    const HybridBedrock *t = (const HybridBedrock *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->send_form(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Loot_roll(ConfCall *c, const void *table) {
    const HybridLoot *t = (const HybridLoot *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridKey a2;
    a2 = conf_key(c);
    const HybridLootParams *a3;
    { HybridLootParams *p5 = (HybridLootParams *)conf_alloc(c, sizeof *p5);
    conf_fill_LootParams(c, &(*p5));
    a3 = p5; }
    HybridListSink_ItemStack sink = {(uint32_t)sizeof sink, c, conf_push_ItemStack};
    const HybridListSink_ItemStack *out = &sink;
    return conf_done(c, t->roll(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Raids_list(ConfCall *c, const void *table) {
    const HybridRaids *t = (const HybridRaids *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridListSink_RaidInfo sink = {(uint32_t)sizeof sink, c, conf_push_RaidInfo};
    const HybridListSink_RaidInfo *out = &sink;
    return conf_done(c, t->list(conf_ctx(c), a1, out));
}

static HybridStatus conf_call_Raids_raiders(ConfCall *c, const void *table) {
    const HybridRaids *t = (const HybridRaids *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->raiders(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Raids_heroes(ConfCall *c, const void *table) {
    const HybridRaids *t = (const HybridRaids *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->heroes(conf_ctx(c), a1, a2, out));
}

static HybridStatus conf_call_Raids_set_bad_omen(ConfCall *c, const void *table) {
    const HybridRaids *t = (const HybridRaids *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->set_bad_omen(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Maps_info(ConfCall *c, const void *table) {
    const HybridMaps *t = (const HybridMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    struct { HybridMapInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridMapInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->info(c->plugin, a1, out));
}

static HybridStatus conf_call_Maps_set_info(ConfCall *c, const void *table) {
    const HybridMaps *t = (const HybridMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    const HybridMapInfo *a2;
    { HybridMapInfo *p3 = (HybridMapInfo *)conf_alloc(c, sizeof *p3);
    conf_fill_MapInfo(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->set_info(c->plugin, a1, a2));
}

static HybridStatus conf_call_Maps_create(ConfCall *c, const void *table) {
    const HybridMaps *t = (const HybridMaps *)table;
    HybridKey a1;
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

static HybridStatus conf_call_Maps_colors(ConfCall *c, const void *table) {
    const HybridMaps *t = (const HybridMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridItemsMut_u8 a2;
    { uint8_t *e3 = (uint8_t *)conf_alloc(c, 4 * sizeof *e3);
    a2.ptr = e3; a2.len = conf_count(c, 4); }
    return conf_done(c, t->colors(c->plugin, a1, a2));
}

static HybridStatus conf_call_Maps_holders(ConfCall *c, const void *table) {
    const HybridMaps *t = (const HybridMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridListSink_Uuid sink = {(uint32_t)sizeof sink, c, conf_push_Uuid};
    const HybridListSink_Uuid *out = &sink;
    return conf_done(c, t->holders(c->plugin, a1, out));
}

static HybridStatus conf_call_Maps_set_plugin_drawn(ConfCall *c, const void *table) {
    const HybridMaps *t = (const HybridMaps *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->set_plugin_drawn(c->plugin, a1, a2));
}

static HybridStatus conf_call_Worldgen_transform(ConfCall *c, const void *table) {
    const HybridWorldgen *t = (const HybridWorldgen *)table;
    const HybridStructureTransformer *a1;
    { HybridStructureTransformer *p1 = (HybridStructureTransformer *)conf_alloc(c, sizeof *p1);
    conf_fill_StructureTransformer(c, &(*p1));
    a1 = p1; }
    return conf_done(c, t->transform(c->plugin, a1));
}

static HybridStatus conf_call_Client_bar_create(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    const HybridBarSpec *a1;
    { HybridBarSpec *p1 = (HybridBarSpec *)conf_alloc(c, sizeof *p1);
    conf_fill_BarSpec(c, &(*p1));
    a1 = p1; }
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->bar_create(c->plugin, a1, out));
}

static HybridStatus conf_call_Client_bar_set(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const HybridBarSpec *a2;
    { HybridBarSpec *p3 = (HybridBarSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_BarSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->bar_set(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_bar_show(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridItems_Uuid a2;
    { HybridUuid *e3 = (HybridUuid *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_uuid(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->bar_show(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_bar_release(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->bar_release(c->plugin, a1));
}

static HybridStatus conf_call_Client_board_create(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->board_create(c->plugin, out));
}

static HybridStatus conf_call_Client_board_objective(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const HybridObjectiveSpec *a2;
    { HybridObjectiveSpec *p3 = (HybridObjectiveSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_ObjectiveSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->board_objective(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_board_objective_remove(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->board_objective_remove(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_board_display(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->board_display(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_board_score(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    const HybridScoreSpec *a4;
    { HybridScoreSpec *p7 = (HybridScoreSpec *)conf_alloc(c, sizeof *p7);
    conf_fill_ScoreSpec(c, &(*p7));
    a4 = p7; }
    return conf_done(c, t->board_score(c->plugin, a1, a2, a3, a4));
}

static HybridStatus conf_call_Client_board_score_reset(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridStr a2;
    a2 = conf_str(c);
    HybridStr a3;
    a3 = conf_str(c);
    return conf_done(c, t->board_score_reset(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_board_team(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const HybridTeamSpec *a2;
    { HybridTeamSpec *p3 = (HybridTeamSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_TeamSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->board_team(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_board_team_remove(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->board_team_remove(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_board_team_members(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    HybridStr a2;
    a2 = conf_str(c);
    HybridItems_Str a3;
    { HybridStr *e5 = (HybridStr *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_str(c);
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    HybridBool a4;
    a4 = conf_bool(c);
    return conf_done(c, t->board_team_members(c->plugin, a1, a2, a3, a4));
}

static HybridStatus conf_call_Client_board_show(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->board_show(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_board_release(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->board_release(c->plugin, a1));
}

static HybridStatus conf_call_Client_set_border(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridClientBorder *a2;
    { HybridClientBorder *p3 = (HybridClientBorder *)conf_alloc(c, sizeof *p3);
    conf_fill_ClientBorder(c, &(*p3));
    a2 = conf_opt(c, p3); }
    return conf_done(c, t->set_border(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_animate(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    const HybridAnimationSpec *a2;
    { HybridAnimationSpec *p3 = (HybridAnimationSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_AnimationSpec(c, &(*p3));
    a2 = p3; }
    HybridItems_Uuid a3;
    { HybridUuid *e7 = (HybridUuid *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = conf_uuid(c);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->animate(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_block_damage(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridItems_Uuid a5;
    { HybridUuid *e9 = (HybridUuid *)conf_alloc(c, 1 * sizeof *e9);
    e9[0] = conf_uuid(c);
    a5.ptr = e9; a5.len = conf_count(c, 1); }
    return conf_done(c, t->block_damage(c->plugin, a1, a2, a3, a4, a5));
}

static HybridStatus conf_call_Client_level_event(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    const HybridLevelEventSpec *a2;
    { HybridLevelEventSpec *p3 = (HybridLevelEventSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_LevelEventSpec(c, &(*p3));
    a2 = p3; }
    HybridItems_Uuid a3;
    { HybridUuid *e7 = (HybridUuid *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = conf_uuid(c);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->level_event(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_show_health(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    float a2;
    a2 = (float)conf_float(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    float a4;
    a4 = (float)conf_float(c);
    return conf_done(c, t->show_health(c->plugin, a1, a2, a3, a4));
}

static HybridStatus conf_call_Client_show_experience(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    float a2;
    a2 = (float)conf_float(c);
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->show_experience(c->plugin, a1, a2, a3, a4));
}

static HybridStatus conf_call_Client_show_effect(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    const HybridShownEffect *a3;
    { HybridShownEffect *p5 = (HybridShownEffect *)conf_alloc(c, sizeof *p5);
    conf_fill_ShownEffect(c, &(*p5));
    a3 = p5; }
    return conf_done(c, t->show_effect(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_hide_effect(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridKey a3;
    a3 = conf_key(c);
    return conf_done(c, t->hide_effect(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_camera(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->camera(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_clear_title(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBool a2;
    a2 = conf_bool(c);
    return conf_done(c, t->clear_title(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_show_screen(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->show_screen(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_look_at(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    const HybridLookSpec *a2;
    { HybridLookSpec *p3 = (HybridLookSpec *)conf_alloc(c, sizeof *p3);
    conf_fill_LookSpec(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->look_at(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_show_op_level(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->show_op_level(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_show_block_entity(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridBlockPos a2;
    a2 = conf_pos(c);
    HybridKey a3;
    a3 = conf_key(c);
    HybridBytes a4;
    a4 = conf_bytes(c);
    return conf_done(c, t->show_block_entity(c->plugin, a1, a2, a3, a4));
}

static HybridStatus conf_call_Client_fake_spawn(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    const HybridFakeEntitySpec *a1;
    { HybridFakeEntitySpec *p1 = (HybridFakeEntitySpec *)conf_alloc(c, sizeof *p1);
    conf_fill_FakeEntitySpec(c, &(*p1));
    a1 = p1; }
    struct { int32_t v; uint8_t canary[CONF_CANARY]; } o;
    int32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->fake_spawn(c->plugin, a1, out));
}

static HybridStatus conf_call_Client_fake_move(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    const HybridLocation *a2;
    { HybridLocation *p3 = (HybridLocation *)conf_alloc(c, sizeof *p3);
    conf_fill_Location(c, &(*p3));
    a2 = p3; }
    return conf_done(c, t->fake_move(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_fake_data(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridBytes a2;
    a2 = conf_bytes(c);
    return conf_done(c, t->fake_data(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_fake_equipment(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridItems_EquipmentItem a2;
    { HybridEquipmentItem *e3 = (HybridEquipmentItem *)conf_alloc(c, 1 * sizeof *e3);
    conf_fill_EquipmentItem(c, &e3[0]);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    return conf_done(c, t->fake_equipment(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_fake_show(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridItems_Uuid a2;
    { HybridUuid *e3 = (HybridUuid *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_uuid(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->fake_show(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_fake_remove(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    return conf_done(c, t->fake_remove(c->plugin, a1));
}

static HybridStatus conf_call_Client_tab_entry(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    const HybridTabEntry *a1;
    { HybridTabEntry *p1 = (HybridTabEntry *)conf_alloc(c, sizeof *p1);
    conf_fill_TabEntry(c, &(*p1));
    a1 = p1; }
    HybridItems_Uuid a2;
    { HybridUuid *e5 = (HybridUuid *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_uuid(c);
    a2.ptr = e5; a2.len = conf_count(c, 1); }
    return conf_done(c, t->tab_entry(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_tab_remove(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItems_Uuid a2;
    { HybridUuid *e3 = (HybridUuid *)conf_alloc(c, 1 * sizeof *e3);
    e3[0] = conf_uuid(c);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    return conf_done(c, t->tab_remove(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_tab_listed(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridUuid a2;
    a2 = conf_uuid(c);
    HybridBool a3;
    a3 = conf_bool(c);
    return conf_done(c, t->tab_listed(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_map_update(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    int32_t a1;
    a1 = (int32_t)conf_int(c, sizeof(int32_t));
    const HybridMapUpdate *a2;
    { HybridMapUpdate *p3 = (HybridMapUpdate *)conf_alloc(c, sizeof *p3);
    conf_fill_MapUpdate(c, &(*p3));
    a2 = p3; }
    HybridItems_Uuid a3;
    { HybridUuid *e7 = (HybridUuid *)conf_alloc(c, 1 * sizeof *e7);
    e7[0] = conf_uuid(c);
    a3.ptr = e7; a3.len = conf_count(c, 1); }
    return conf_done(c, t->map_update(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_store_cookie(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->store_cookie(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_server_links(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridItems_ServerLink a2;
    { HybridServerLink *e3 = (HybridServerLink *)conf_alloc(c, 1 * sizeof *e3);
    conf_fill_ServerLink(c, &e3[0]);
    a2.ptr = e3; a2.len = conf_count(c, 1); }
    return conf_done(c, t->server_links(c->plugin, a1, a2));
}

static HybridStatus conf_call_Client_chat_completions(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridItems_Str a3;
    { HybridStr *e5 = (HybridStr *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = conf_str(c);
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    return conf_done(c, t->chat_completions(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Client_request_cookie(ConfCall *c, const void *table) {
    const HybridClient *t = (const HybridClient *)table;
    HybridUuid a1;
    a1 = conf_uuid(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->request_cookie(c->plugin, a1, a2));
}

static HybridStatus conf_call_Structures_load(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    HybridBytes a1;
    a1 = conf_bytes(c);
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->load(c->plugin, a1, out));
}

static HybridStatus conf_call_Structures_save(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->save(c->plugin, a1, out));
}

static HybridStatus conf_call_Structures_find(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    HybridStr a1;
    a1 = conf_str(c);
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->find(c->plugin, a1, out));
}

static HybridStatus conf_call_Structures_capture(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridBlockBox a2;
    conf_fill_BlockBox(c, &a2);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { uint64_t v; uint8_t canary[CONF_CANARY]; } o;
    uint64_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->capture(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Structures_place(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    const HybridPlaceSpec *a3;
    { HybridPlaceSpec *p5 = (HybridPlaceSpec *)conf_alloc(c, sizeof *p5);
    conf_fill_PlaceSpec(c, &(*p5));
    a3 = p5; }
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->place(conf_ctx(c), a1, a2, a3, out));
}

static HybridStatus conf_call_Structures_info(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    struct { HybridTemplateInfo v; uint8_t canary[CONF_CANARY]; } o;
    HybridTemplateInfo *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->info(c->plugin, a1, out));
}

static HybridStatus conf_call_Structures_release(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    uint64_t a1;
    a1 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    return conf_done(c, t->release(c->plugin, a1));
}

static HybridStatus conf_call_Structures_store(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    HybridStr a1;
    a1 = conf_str(c);
    uint64_t a2;
    a2 = (uint64_t)conf_uint(c, sizeof(uint64_t));
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->store(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Structures_forget(ConfCall *c, const void *table) {
    const HybridStructures *t = (const HybridStructures *)table;
    HybridStr a1;
    a1 = conf_str(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    return conf_done(c, t->forget(c->plugin, a1, a2));
}

static HybridStatus conf_call_Trim_world(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    struct { HybridTrimWorld v; uint8_t canary[CONF_CANARY]; } o;
    HybridTrimWorld *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->world(c->plugin, a1, out));
}

static HybridStatus conf_call_Trim_generator(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->generator(c->plugin, a1, out));
}

static HybridStatus conf_call_Trim_dimension(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->dimension(c->plugin, a1, out));
}

static HybridStatus conf_call_Trim_regions(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    uint32_t a2;
    a2 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    HybridListSink_TrimRegion sink = {(uint32_t)sizeof sink, c, conf_push_TrimRegion};
    const HybridListSink_TrimRegion *out = &sink;
    return conf_done(c, t->regions(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Trim_scan_region(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int64_t a4;
    a4 = (int64_t)conf_int(c, sizeof(int64_t));
    HybridListSink_TrimChunk sink = {(uint32_t)sizeof sink, c, conf_push_TrimChunk};
    const HybridListSink_TrimChunk *out = &sink;
    return conf_done(c, t->scan_region(c->plugin, a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Trim_places(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridListSink_TrimArea sink = {(uint32_t)sizeof sink, c, conf_push_TrimArea};
    const HybridListSink_TrimArea *out = &sink;
    return conf_done(c, t->places(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Trim_poi_places(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    int32_t a2;
    a2 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a3;
    a3 = (int32_t)conf_int(c, sizeof(int32_t));
    int32_t a4;
    a4 = (int32_t)conf_int(c, sizeof(int32_t));
    HybridListSink_TrimArea sink = {(uint32_t)sizeof sink, c, conf_push_TrimArea};
    const HybridListSink_TrimArea *out = &sink;
    return conf_done(c, t->poi_places(c->plugin, a1, a2, a3, a4, out));
}

static HybridStatus conf_call_Trim_run_create(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->run_create(c->plugin, a1, out));
}

static HybridStatus conf_call_Trim_runs(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStrBuf *out = conf_strbuf(c);
    return conf_done(c, t->runs(c->plugin, a1, out));
}

static HybridStatus conf_call_Trim_run_info(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { HybridTrimRun v; uint8_t canary[CONF_CANARY]; } o;
    HybridTrimRun *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->run_info(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Trim_run_read(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    const HybridByteSink *out = conf_bytesink(c);
    return conf_done(c, t->run_read(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Trim_run_write(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridBytes a3;
    a3 = conf_bytes(c);
    return conf_done(c, t->run_write(c->plugin, a1, a2, a3));
}

static HybridStatus conf_call_Trim_run_remove(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    return conf_done(c, t->run_remove(c->plugin, a1, a2));
}

static HybridStatus conf_call_Trim_remove(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    HybridItems_i64 a3;
    { int64_t *e5 = (int64_t *)conf_alloc(c, 1 * sizeof *e5);
    e5[0] = (int64_t)conf_int(c, sizeof(int64_t));
    a3.ptr = e5; a3.len = conf_count(c, 1); }
    HybridItems_u64 a4;
    { uint64_t *e9 = (uint64_t *)conf_alloc(c, 1 * sizeof *e9);
    e9[0] = (uint64_t)conf_uint(c, sizeof(uint64_t));
    a4.ptr = e9; a4.len = conf_count(c, 1); }
    int64_t a5;
    a5 = (int64_t)conf_int(c, sizeof(int64_t));
    struct { HybridTrimRemoved v; uint8_t canary[CONF_CANARY]; } o;
    HybridTrimRemoved *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->remove(c->plugin, a1, a2, a3, a4, a5, out));
}

static HybridStatus conf_call_Trim_undo_files(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    struct { uint32_t v; uint8_t canary[CONF_CANARY]; } o;
    uint32_t *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->undo_files(c->plugin, a1, a2, out));
}

static HybridStatus conf_call_Trim_restore(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridWorldHandle a1;
    a1 = conf_world(c);
    HybridStr a2;
    a2 = conf_str(c);
    uint32_t a3;
    a3 = (uint32_t)conf_uint(c, sizeof(uint32_t));
    struct { HybridTrimRestored v; uint8_t canary[CONF_CANARY]; } o;
    HybridTrimRestored *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_SIZED);
    return conf_done(c, t->restore(c->plugin, a1, a2, a3, out));
}

static HybridStatus conf_call_Trim_backup(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    HybridStr a1;
    a1 = conf_str(c);
    return conf_done(c, t->backup(c->plugin, a1));
}

static HybridStatus conf_call_Trim_busy(ConfCall *c, const void *table) {
    const HybridTrim *t = (const HybridTrim *)table;
    struct { HybridBool v; uint8_t canary[CONF_CANARY]; } o;
    HybridBool *out = &o.v;
    conf_out(c, out, sizeof o.v, o.canary, CONF_OUT_VALUE);
    return conf_done(c, t->busy(c->plugin, out));
}

#define CONF_INTERFACES 31
static const ConfInterface conf_interfaces[CONF_INTERFACES] = {
    {"hybrid.lifecycle", HYBRID_LIFECYCLE_MAJOR, HYBRID_LIFECYCLE_MINOR, sizeof(HybridLifecycle), CONF_TIER_CORE},
    {"hybrid.data", HYBRID_DATA_MAJOR, HYBRID_DATA_MINOR, sizeof(HybridData), CONF_TIER_CORE},
    {"hybrid.events", HYBRID_EVENTS_MAJOR, HYBRID_EVENTS_MINOR, sizeof(HybridEvents), CONF_TIER_CORE},
    {"hybrid.commands", HYBRID_COMMANDS_MAJOR, HYBRID_COMMANDS_MINOR, sizeof(HybridCommands), CONF_TIER_CORE},
    {"hybrid.players", HYBRID_PLAYERS_MAJOR, HYBRID_PLAYERS_MINOR, sizeof(HybridPlayers), CONF_TIER_CORE},
    {"hybrid.scoreboard", HYBRID_SCOREBOARD_MAJOR, HYBRID_SCOREBOARD_MINOR, sizeof(HybridScoreboard), CONF_TIER_COMMON},
    {"hybrid.bossbars", HYBRID_BOSS_BARS_MAJOR, HYBRID_BOSS_BARS_MINOR, sizeof(HybridBossBars), CONF_TIER_COMMON},
    {"hybrid.server", HYBRID_SERVER_MAJOR, HYBRID_SERVER_MINOR, sizeof(HybridServer), CONF_TIER_CORE},
    {"hybrid.entities", HYBRID_ENTITIES_MAJOR, HYBRID_ENTITIES_MINOR, sizeof(HybridEntities), CONF_TIER_COMMON},
    {"hybrid.ai", HYBRID_AI_MAJOR, HYBRID_AI_MINOR, sizeof(HybridAi), CONF_TIER_COMMON},
    {"hybrid.worlds", HYBRID_WORLDS_MAJOR, HYBRID_WORLDS_MINOR, sizeof(HybridWorlds), CONF_TIER_CORE},
    {"hybrid.blocks", HYBRID_BLOCKS_MAJOR, HYBRID_BLOCKS_MINOR, sizeof(HybridBlocks), CONF_TIER_COMMON},
    {"hybrid.chunks", HYBRID_CHUNKS_MAJOR, HYBRID_CHUNKS_MINOR, sizeof(HybridChunks), CONF_TIER_COMMON},
    {"hybrid.items", HYBRID_ITEMS_MAJOR, HYBRID_ITEMS_MINOR, sizeof(HybridItems), CONF_TIER_COMMON},
    {"hybrid.inventories", HYBRID_INVENTORIES_MAJOR, HYBRID_INVENTORIES_MINOR, sizeof(HybridInventories), CONF_TIER_COMMON},
    {"hybrid.menu_targets", HYBRID_MENU_TARGETS_MAJOR, HYBRID_MENU_TARGETS_MINOR, sizeof(HybridMenuTargets), CONF_TIER_COMMON},
    {"hybrid.menu_storage", HYBRID_MENU_STORAGE_MAJOR, HYBRID_MENU_STORAGE_MINOR, sizeof(HybridMenuStorage), CONF_TIER_COMMON},
    {"hybrid.recipes", HYBRID_RECIPES_MAJOR, HYBRID_RECIPES_MINOR, sizeof(HybridRecipes), CONF_TIER_COMMON},
    {"hybrid.advancements", HYBRID_ADVANCEMENTS_MAJOR, HYBRID_ADVANCEMENTS_MINOR, sizeof(HybridAdvancements), CONF_TIER_COMMON},
    {"hybrid.scheduler", HYBRID_SCHEDULER_MAJOR, HYBRID_SCHEDULER_MINOR, sizeof(HybridScheduler), CONF_TIER_CORE},
    {"hybrid.network", HYBRID_NETWORK_MAJOR, HYBRID_NETWORK_MINOR, sizeof(HybridNetwork), CONF_TIER_COMMON},
    {"hybrid.slots", HYBRID_SLOTS_MAJOR, HYBRID_SLOTS_MINOR, sizeof(HybridSlots), CONF_TIER_COMMON},
    {"hybrid.hosting", HYBRID_HOSTING_MAJOR, HYBRID_HOSTING_MINOR, sizeof(HybridHosting), CONF_TIER_EXTENSION},
    {"hybrid.bedrock", HYBRID_BEDROCK_MAJOR, HYBRID_BEDROCK_MINOR, sizeof(HybridBedrock), CONF_TIER_EXTENSION},
    {"hybrid.loot", HYBRID_LOOT_MAJOR, HYBRID_LOOT_MINOR, sizeof(HybridLoot), CONF_TIER_COMMON},
    {"hybrid.raids", HYBRID_RAIDS_MAJOR, HYBRID_RAIDS_MINOR, sizeof(HybridRaids), CONF_TIER_COMMON},
    {"hybrid.maps", HYBRID_MAPS_MAJOR, HYBRID_MAPS_MINOR, sizeof(HybridMaps), CONF_TIER_COMMON},
    {"hybrid.worldgen", HYBRID_WORLDGEN_MAJOR, HYBRID_WORLDGEN_MINOR, sizeof(HybridWorldgen), CONF_TIER_COMMON},
    {"hybrid.client", HYBRID_CLIENT_MAJOR, HYBRID_CLIENT_MINOR, sizeof(HybridClient), CONF_TIER_COMMON},
    {"hybrid.structures", HYBRID_STRUCTURES_MAJOR, HYBRID_STRUCTURES_MINOR, sizeof(HybridStructures), CONF_TIER_COMMON},
    {"hybrid.trim", HYBRID_TRIM_MAJOR, HYBRID_TRIM_MINOR, sizeof(HybridTrim), CONF_TIER_EXTENSION},
};

#define CONF_FUNCTIONS 558
static const ConfFunction conf_functions[CONF_FUNCTIONS] = {
    {0, "data_dir", offsetof(HybridLifecycle, data_dir), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_OUT, conf_call_Lifecycle_data_dir},
    {0, "plugins", offsetof(HybridLifecycle, plugins), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_LIST_OUT, conf_call_Lifecycle_plugins},
    {0, "provide_service", offsetof(HybridLifecycle, provide_service), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Lifecycle_provide_service},
    {0, "withdraw_service", offsetof(HybridLifecycle, withdraw_service), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Lifecycle_withdraw_service},
    {0, "find_service", offsetof(HybridLifecycle, find_service), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Lifecycle_find_service},
    {0, "keep_awake", offsetof(HybridLifecycle, keep_awake), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Lifecycle_keep_awake},
    {1, "config_load", offsetof(HybridData, config_load), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_load},
    {1, "config_string", offsetof(HybridData, config_string), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Data_config_string},
    {1, "config_int", offsetof(HybridData, config_int), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_int},
    {1, "config_float", offsetof(HybridData, config_float), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_float},
    {1, "config_bool", offsetof(HybridData, config_bool), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_bool},
    {1, "config_toml", offsetof(HybridData, config_toml), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Data_config_toml},
    {1, "config_set", offsetof(HybridData, config_set), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_config_set},
    {1, "config_save", offsetof(HybridData, config_save), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Data_config_save},
    {1, "server_rule", offsetof(HybridData, server_rule), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Data_server_rule},
    {1, "key", offsetof(HybridData, key), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Data_key},
    {1, "key_name", offsetof(HybridData, key_name), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_OUT, conf_call_Data_key_name},
    {1, "registry_entries", offsetof(HybridData, registry_entries), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Data_registry_entries},
    {1, "registry_entry", offsetof(HybridData, registry_entry), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Data_registry_entry},
    {1, "registry_tags", offsetof(HybridData, registry_tags), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Data_registry_tags},
    {1, "tag_entries", offsetof(HybridData, tag_entries), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Data_tag_entries},
    {1, "data_pack_dir", offsetof(HybridData, data_pack_dir), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Data_data_pack_dir},
    {1, "data_packs", offsetof(HybridData, data_packs), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Data_data_packs},
    {1, "block_type", offsetof(HybridData, block_type), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_block_type},
    {1, "item_type", offsetof(HybridData, item_type), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_item_type},
    {1, "block_state_info", offsetof(HybridData, block_state_info), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_block_state_info},
    {1, "entity_type", offsetof(HybridData, entity_type), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_entity_type},
    {1, "attribute", offsetof(HybridData, attribute), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Data_attribute},
    {1, "modify_registry", offsetof(HybridData, modify_registry), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Data_modify_registry},
    {1, "game", offsetof(HybridData, game), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_LIST_OUT, conf_call_Data_game},
    {2, "subscribe", offsetof(HybridEvents, subscribe), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Events_subscribe},
    {2, "unsubscribe", offsetof(HybridEvents, unsubscribe), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Events_unsubscribe},
    {2, "kind_of", offsetof(HybridEvents, kind_of), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Events_kind_of},
    {2, "fire", offsetof(HybridEvents, fire), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Events_fire},
    {2, "fired_kinds", offsetof(HybridEvents, fired_kinds), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_LIST_OUT, conf_call_Events_fired_kinds},
    {2, "take_stages", offsetof(HybridEvents, take_stages), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Events_take_stages},
    {2, "fire_voice", offsetof(HybridEvents, fire_voice), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Events_fire_voice},
    {3, "add", offsetof(HybridCommands, add), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Commands_add},
    {3, "run_console", offsetof(HybridCommands, run_console), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Commands_run_console},
    {3, "update", offsetof(HybridCommands, update), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Commands_update},
    {3, "register_permission", offsetof(HybridCommands, register_permission), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Commands_register_permission},
    {3, "has_permission", offsetof(HybridCommands, has_permission), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Commands_has_permission},
    {3, "run", offsetof(HybridCommands, run), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Commands_run},
    {3, "server_commands", offsetof(HybridCommands, server_commands), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Commands_server_commands},
    {3, "grant", offsetof(HybridCommands, grant), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Commands_grant},
    {3, "revoke", offsetof(HybridCommands, revoke), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Commands_revoke},
    {3, "remove", offsetof(HybridCommands, remove), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Commands_remove},
    {3, "storage", offsetof(HybridCommands, storage), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_BYTES_OUT, conf_call_Commands_storage},
    {3, "set_storage", offsetof(HybridCommands, set_storage), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Commands_set_storage},
    {3, "storage_keys", offsetof(HybridCommands, storage_keys), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Commands_storage_keys},
    {4, "online", offsetof(HybridPlayers, online), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_online},
    {4, "find", offsetof(HybridPlayers, find), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_find},
    {4, "name", offsetof(HybridPlayers, name), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Players_name},
    {4, "info", offsetof(HybridPlayers, info), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_info},
    {4, "client", offsetof(HybridPlayers, client), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_client},
    {4, "send_message", offsetof(HybridPlayers, send_message), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_send_message},
    {4, "send_action_bar", offsetof(HybridPlayers, send_action_bar), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_send_action_bar},
    {4, "send_title", offsetof(HybridPlayers, send_title), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_title},
    {4, "set_tab_list", offsetof(HybridPlayers, set_tab_list), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_set_tab_list},
    {4, "play_sound", offsetof(HybridPlayers, play_sound), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_play_sound},
    {4, "stop_sound", offsetof(HybridPlayers, stop_sound), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_stop_sound},
    {4, "spawn_particle", offsetof(HybridPlayers, spawn_particle), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_spawn_particle},
    {4, "kick", offsetof(HybridPlayers, kick), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_kick},
    {4, "transfer", offsetof(HybridPlayers, transfer), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_transfer},
    {4, "move_to", offsetof(HybridPlayers, move_to), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_move_to},
    {4, "saved_data", offsetof(HybridPlayers, saved_data), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_BYTES_OUT, conf_call_Players_saved_data},
    {4, "save_data", offsetof(HybridPlayers, save_data), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_save_data},
    {4, "state", offsetof(HybridPlayers, state), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX, conf_call_Players_state},
    {4, "statistic", offsetof(HybridPlayers, statistic), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_statistic},
    {4, "set_statistic", offsetof(HybridPlayers, set_statistic), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_set_statistic},
    {4, "advancement_done", offsetof(HybridPlayers, advancement_done), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_advancement_done},
    {4, "set_advancement", offsetof(HybridPlayers, set_advancement), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_set_advancement},
    {4, "set_entity_hidden", offsetof(HybridPlayers, set_entity_hidden), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_set_entity_hidden},
    {4, "show_dialog", offsetof(HybridPlayers, show_dialog), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_show_dialog},
    {4, "clear_dialog", offsetof(HybridPlayers, clear_dialog), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_clear_dialog},
    {4, "chat", offsetof(HybridPlayers, chat), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_chat},
    {4, "send_block_changes", offsetof(HybridPlayers, send_block_changes), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_block_changes},
    {4, "send_sign", offsetof(HybridPlayers, send_sign), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_sign},
    {4, "send_equipment", offsetof(HybridPlayers, send_equipment), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_equipment},
    {4, "push_resource_pack", offsetof(HybridPlayers, push_resource_pack), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_push_resource_pack},
    {4, "pop_resource_pack", offsetof(HybridPlayers, pop_resource_pack), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_pop_resource_pack},
    {4, "set_list_name", offsetof(HybridPlayers, set_list_name), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_set_list_name},
    {4, "set_list_order", offsetof(HybridPlayers, set_list_order), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_set_list_order},
    {4, "cooldown", offsetof(HybridPlayers, cooldown), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_cooldown},
    {4, "set_cooldown", offsetof(HybridPlayers, set_cooldown), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_set_cooldown},
    {4, "open_book", offsetof(HybridPlayers, open_book), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Players_open_book},
    {4, "open_sign", offsetof(HybridPlayers, open_sign), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_open_sign},
    {4, "play_times", offsetof(HybridPlayers, play_times), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_play_times},
    {4, "set_profile", offsetof(HybridPlayers, set_profile), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Players_set_profile},
    {4, "open_merchant", offsetof(HybridPlayers, open_merchant), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_open_merchant},
    {4, "sent_chunks", offsetof(HybridPlayers, sent_chunks), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Players_sent_chunks},
    {4, "position", offsetof(HybridPlayers, position), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_position},
    {4, "positions", offsetof(HybridPlayers, positions), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_positions},
    {4, "set_display_name", offsetof(HybridPlayers, set_display_name), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Players_set_display_name},
    {4, "profile_properties", offsetof(HybridPlayers, profile_properties), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Players_profile_properties},
    {4, "load_data", offsetof(HybridPlayers, load_data), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_load_data},
    {4, "refresh", offsetof(HybridPlayers, refresh), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_refresh},
    {4, "save_live", offsetof(HybridPlayers, save_live), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_save_live},
    {4, "known", offsetof(HybridPlayers, known), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_known},
    {4, "send_chat", offsetof(HybridPlayers, send_chat), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_send_chat},
    {4, "delete_chat", offsetof(HybridPlayers, delete_chat), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_delete_chat},
    {4, "resend_inventory", offsetof(HybridPlayers, resend_inventory), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_resend_inventory},
    {4, "request_respawn", offsetof(HybridPlayers, request_respawn), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Players_request_respawn},
    {4, "spectator_target", offsetof(HybridPlayers, spectator_target), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX, conf_call_Players_spectator_target},
    {4, "move_now", offsetof(HybridPlayers, move_now), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Players_move_now},
    {4, "hidden_by_default", offsetof(HybridPlayers, hidden_by_default), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_hidden_by_default},
    {4, "snapshot", offsetof(HybridPlayers, snapshot), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Players_snapshot},
    {4, "snapshots", offsetof(HybridPlayers, snapshots), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Players_snapshots},
    {5, "objective_add", offsetof(HybridScoreboard, objective_add), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_add},
    {5, "objective_remove", offsetof(HybridScoreboard, objective_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_remove},
    {5, "objective_display", offsetof(HybridScoreboard, objective_display), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_display},
    {5, "score", offsetof(HybridScoreboard, score), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score},
    {5, "score_set", offsetof(HybridScoreboard, score_set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_set},
    {5, "score_reset", offsetof(HybridScoreboard, score_reset), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_reset},
    {5, "team_add", offsetof(HybridScoreboard, team_add), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_add},
    {5, "team_remove", offsetof(HybridScoreboard, team_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_remove},
    {5, "team_join", offsetof(HybridScoreboard, team_join), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_join},
    {5, "team_leave", offsetof(HybridScoreboard, team_leave), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_leave},
    {5, "team_set", offsetof(HybridScoreboard, team_set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_team_set},
    {5, "team_of", offsetof(HybridScoreboard, team_of), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STR_OUT, conf_call_Scoreboard_team_of},
    {5, "teams", offsetof(HybridScoreboard, teams), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Scoreboard_teams},
    {5, "team", offsetof(HybridScoreboard, team), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Scoreboard_team},
    {5, "objectives", offsetof(HybridScoreboard, objectives), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Scoreboard_objectives},
    {5, "objective_set", offsetof(HybridScoreboard, objective_set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_set},
    {5, "objective_set_format", offsetof(HybridScoreboard, objective_set_format), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_objective_set_format},
    {5, "scores", offsetof(HybridScoreboard, scores), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Scoreboard_scores},
    {5, "holders", offsetof(HybridScoreboard, holders), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Scoreboard_holders},
    {5, "score_set_locked", offsetof(HybridScoreboard, score_set_locked), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_set_locked},
    {5, "score_set_display", offsetof(HybridScoreboard, score_set_display), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_set_display},
    {5, "score_set_format", offsetof(HybridScoreboard, score_set_format), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Scoreboard_score_set_format},
    {6, "create", offsetof(HybridBossBars, create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_create},
    {6, "remove", offsetof(HybridBossBars, remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_remove},
    {6, "get", offsetof(HybridBossBars, get), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_get},
    {6, "set", offsetof(HybridBossBars, set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_set},
    {6, "set_name", offsetof(HybridBossBars, set_name), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_set_name},
    {6, "show", offsetof(HybridBossBars, show), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_BossBars_show},
    {6, "list", offsetof(HybridBossBars, list), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_BossBars_list},
    {6, "info", offsetof(HybridBossBars, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_BossBars_info},
    {6, "entity_bar", offsetof(HybridBossBars, entity_bar), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_BossBars_entity_bar},
    {6, "set_entity_bar", offsetof(HybridBossBars, set_entity_bar), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_BossBars_set_entity_bar},
    {6, "set_entity_bar_name", offsetof(HybridBossBars, set_entity_bar_name), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_BossBars_set_entity_bar_name},
    {6, "show_entity_bar", offsetof(HybridBossBars, show_entity_bar), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_BossBars_show_entity_bar},
    {7, "stats", offsetof(HybridServer, stats), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_stats},
    {7, "set_motd", offsetof(HybridServer, set_motd), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_set_motd},
    {7, "broadcast", offsetof(HybridServer, broadcast), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_broadcast},
    {7, "access_set", offsetof(HybridServer, access_set), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_access_set},
    {7, "access_get", offsetof(HybridServer, access_get), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_access_get},
    {7, "access_list", offsetof(HybridServer, access_list), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Server_access_list},
    {7, "tick_state", offsetof(HybridServer, tick_state), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_tick_state},
    {7, "set_pause_allowed", offsetof(HybridServer, set_pause_allowed), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_pause_allowed},
    {7, "save_players", offsetof(HybridServer, save_players), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_save_players},
    {7, "whitelist_enforced", offsetof(HybridServer, whitelist_enforced), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_whitelist_enforced},
    {7, "set_whitelist_enforced", offsetof(HybridServer, set_whitelist_enforced), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_whitelist_enforced},
    {7, "spawn_protection", offsetof(HybridServer, spawn_protection), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_spawn_protection},
    {7, "set_spawn_protection", offsetof(HybridServer, set_spawn_protection), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_spawn_protection},
    {7, "respawn_world", offsetof(HybridServer, respawn_world), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_respawn_world},
    {7, "maintenance", offsetof(HybridServer, maintenance), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Server_maintenance},
    {7, "set_maintenance", offsetof(HybridServer, set_maintenance), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_set_maintenance},
    {7, "schedule_restart", offsetof(HybridServer, schedule_restart), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Server_schedule_restart},
    {7, "cancel_restart", offsetof(HybridServer, cancel_restart), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Server_cancel_restart},
    {7, "start_backup", offsetof(HybridServer, start_backup), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Server_start_backup},
    {7, "start_pregen", offsetof(HybridServer, start_pregen), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Server_start_pregen},
    {7, "cancel_pregen", offsetof(HybridServer, cancel_pregen), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Server_cancel_pregen},
    {7, "tick_times", offsetof(HybridServer, tick_times), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Server_tick_times},
    {7, "set_max_players", offsetof(HybridServer, set_max_players), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_max_players},
    {7, "set_pause_when_empty", offsetof(HybridServer, set_pause_when_empty), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_set_pause_when_empty},
    {7, "set_respawn_world", offsetof(HybridServer, set_respawn_world), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Server_set_respawn_world},
    {7, "update_resources", offsetof(HybridServer, update_resources), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_update_resources},
    {7, "next_entity_id", offsetof(HybridServer, next_entity_id), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_next_entity_id},
    {7, "frozen_ticks_to_run", offsetof(HybridServer, frozen_ticks_to_run), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_frozen_ticks_to_run},
    {7, "ban_entries", offsetof(HybridServer, ban_entries), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Server_ban_entries},
    {7, "idle_timeout", offsetof(HybridServer, idle_timeout), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_idle_timeout},
    {7, "default_game_mode", offsetof(HybridServer, default_game_mode), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_default_game_mode},
    {7, "request_sprint", offsetof(HybridServer, request_sprint), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Server_request_sprint},
    {7, "save_players_now", offsetof(HybridServer, save_players_now), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Server_save_players_now},
    {8, "location", offsetof(HybridEntities, location), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_location},
    {8, "kind", offsetof(HybridEntities, kind), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_kind},
    {8, "teleport", offsetof(HybridEntities, teleport), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_teleport},
    {8, "set_velocity", offsetof(HybridEntities, set_velocity), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_set_velocity},
    {8, "spawn", offsetof(HybridEntities, spawn), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Entities_spawn},
    {8, "remove", offsetof(HybridEntities, remove), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_remove},
    {8, "near", offsetof(HybridEntities, near), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Entities_near},
    {8, "in_box", offsetof(HybridEntities, in_box), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Entities_in_box},
    {8, "get", offsetof(HybridEntities, get), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_get},
    {8, "set", offsetof(HybridEntities, set), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_set},
    {8, "name", offsetof(HybridEntities, name), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Entities_name},
    {8, "set_name", offsetof(HybridEntities, set_name), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_set_name},
    {8, "passengers", offsetof(HybridEntities, passengers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Entities_passengers},
    {8, "vehicle", offsetof(HybridEntities, vehicle), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_vehicle},
    {8, "mount", offsetof(HybridEntities, mount), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_mount},
    {8, "dismount", offsetof(HybridEntities, dismount), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_dismount},
    {8, "attribute", offsetof(HybridEntities, attribute), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_attribute},
    {8, "set_attribute_base", offsetof(HybridEntities, set_attribute_base), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_set_attribute_base},
    {8, "modifiers", offsetof(HybridEntities, modifiers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Entities_modifiers},
    {8, "add_modifier", offsetof(HybridEntities, add_modifier), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_add_modifier},
    {8, "remove_modifier", offsetof(HybridEntities, remove_modifier), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_remove_modifier},
    {8, "add_effect", offsetof(HybridEntities, add_effect), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_add_effect},
    {8, "remove_effect", offsetof(HybridEntities, remove_effect), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_remove_effect},
    {8, "nbt", offsetof(HybridEntities, nbt), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Entities_nbt},
    {8, "merge_nbt", offsetof(HybridEntities, merge_nbt), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_merge_nbt},
    {8, "data", offsetof(HybridEntities, data), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Entities_data},
    {8, "set_data", offsetof(HybridEntities, set_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_set_data},
    {8, "remove_data", offsetof(HybridEntities, remove_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Entities_remove_data},
    {8, "data_keys", offsetof(HybridEntities, data_keys), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Entities_data_keys},
    {8, "viewers", offsetof(HybridEntities, viewers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Entities_viewers},
    {8, "register_attribute", offsetof(HybridEntities, register_attribute), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_register_attribute},
    {8, "act", offsetof(HybridEntities, act), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_act},
    {8, "damage", offsetof(HybridEntities, damage), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_damage},
    {8, "act_text", offsetof(HybridEntities, act_text), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Entities_act_text},
    {8, "touch_attribute", offsetof(HybridEntities, touch_attribute), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_touch_attribute},
    {8, "velocity", offsetof(HybridEntities, velocity), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_velocity},
    {8, "get_many", offsetof(HybridEntities, get_many), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Entities_get_many},
    {8, "nbt_bytes", offsetof(HybridEntities, nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_BYTES_OUT, conf_call_Entities_nbt_bytes},
    {8, "merge_nbt_bytes", offsetof(HybridEntities, merge_nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Entities_merge_nbt_bytes},
    {8, "drop_slot", offsetof(HybridEntities, drop_slot), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Entities_drop_slot},
    {8, "prepare_mob", offsetof(HybridEntities, prepare_mob), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Entities_prepare_mob},
    {8, "spawn_prepared", offsetof(HybridEntities, spawn_prepared), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Entities_spawn_prepared},
    {8, "discard_prepared", offsetof(HybridEntities, discard_prepared), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_discard_prepared},
    {8, "prepared_property", offsetof(HybridEntities, prepared_property), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_prepared_property},
    {8, "set_prepared_property", offsetof(HybridEntities, set_prepared_property), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_set_prepared_property},
    {8, "prepared_attribute", offsetof(HybridEntities, prepared_attribute), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_prepared_attribute},
    {8, "set_prepared_base", offsetof(HybridEntities, set_prepared_base), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_set_prepared_base},
    {8, "prepared_slot", offsetof(HybridEntities, prepared_slot), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Entities_prepared_slot},
    {8, "set_prepared_slot", offsetof(HybridEntities, set_prepared_slot), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Entities_set_prepared_slot},
    {8, "prepared_data", offsetof(HybridEntities, prepared_data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Entities_prepared_data},
    {9, "target", offsetof(HybridAi, target), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Ai_target},
    {9, "set_target", offsetof(HybridAi, set_target), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_set_target},
    {9, "navigate", offsetof(HybridAi, navigate), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_navigate},
    {9, "move_to", offsetof(HybridAi, move_to), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_move_to},
    {9, "attack", offsetof(HybridAi, attack), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_attack},
    {9, "add_goal", offsetof(HybridAi, add_goal), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_add_goal},
    {9, "remove_goal", offsetof(HybridAi, remove_goal), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_remove_goal},
    {9, "clear_goals", offsetof(HybridAi, clear_goals), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_clear_goals},
    {9, "spawn_npc", offsetof(HybridAi, spawn_npc), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Ai_spawn_npc},
    {9, "set_npc_profile", offsetof(HybridAi, set_npc_profile), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Ai_set_npc_profile},
    {9, "add_context_goal", offsetof(HybridAi, add_context_goal), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_add_context_goal},
    {9, "goals", offsetof(HybridAi, goals), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Ai_goals},
    {9, "remove_vanilla_goals", offsetof(HybridAi, remove_vanilla_goals), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_remove_vanilla_goals},
    {9, "find_path", offsetof(HybridAi, find_path), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Ai_find_path},
    {9, "path", offsetof(HybridAi, path), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Ai_path},
    {9, "nav_flags", offsetof(HybridAi, nav_flags), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Ai_nav_flags},
    {9, "set_nav_flags", offsetof(HybridAi, set_nav_flags), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_set_nav_flags},
    {9, "look_at", offsetof(HybridAi, look_at), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Ai_look_at},
    {10, "list", offsetof(HybridWorlds, list), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Worlds_list},
    {10, "info", offsetof(HybridWorlds, info), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Worlds_info},
    {10, "find", offsetof(HybridWorlds, find), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Worlds_find},
    {10, "create", offsetof(HybridWorlds, create), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Worlds_create},
    {10, "open", offsetof(HybridWorlds, open), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Worlds_open},
    {10, "unload", offsetof(HybridWorlds, unload), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_unload},
    {10, "time", offsetof(HybridWorlds, time), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_time},
    {10, "set_time", offsetof(HybridWorlds, set_time), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_set_time},
    {10, "weather", offsetof(HybridWorlds, weather), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_weather},
    {10, "set_weather", offsetof(HybridWorlds, set_weather), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_set_weather},
    {10, "game_rule", offsetof(HybridWorlds, game_rule), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Worlds_game_rule},
    {10, "set_game_rule", offsetof(HybridWorlds, set_game_rule), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Worlds_set_game_rule},
    {10, "spawn", offsetof(HybridWorlds, spawn), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_spawn},
    {10, "set_spawn", offsetof(HybridWorlds, set_spawn), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_spawn},
    {10, "border", offsetof(HybridWorlds, border), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_border},
    {10, "set_border", offsetof(HybridWorlds, set_border), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_border},
    {10, "explode", offsetof(HybridWorlds, explode), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_explode},
    {10, "raytrace", offsetof(HybridWorlds, raytrace), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_raytrace},
    {10, "collision_boxes", offsetof(HybridWorlds, collision_boxes), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Worlds_collision_boxes},
    {10, "box_check", offsetof(HybridWorlds, box_check), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_box_check},
    {10, "collide_move", offsetof(HybridWorlds, collide_move), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_collide_move},
    {10, "strike_lightning", offsetof(HybridWorlds, strike_lightning), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_strike_lightning},
    {10, "game_time", offsetof(HybridWorlds, game_time), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_game_time},
    {10, "sky_darken", offsetof(HybridWorlds, sky_darken), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_sky_darken},
    {10, "view_distance", offsetof(HybridWorlds, view_distance), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_view_distance},
    {10, "set_view_distance", offsetof(HybridWorlds, set_view_distance), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_set_view_distance},
    {10, "simulation_distance", offsetof(HybridWorlds, simulation_distance), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_simulation_distance},
    {10, "set_simulation_distance", offsetof(HybridWorlds, set_simulation_distance), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_set_simulation_distance},
    {10, "place_feature", offsetof(HybridWorlds, place_feature), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Worlds_place_feature},
    {10, "spawn_limit", offsetof(HybridWorlds, spawn_limit), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_spawn_limit},
    {10, "set_spawn_limit", offsetof(HybridWorlds, set_spawn_limit), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_spawn_limit},
    {10, "ticks_per_spawn", offsetof(HybridWorlds, ticks_per_spawn), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_ticks_per_spawn},
    {10, "set_ticks_per_spawn", offsetof(HybridWorlds, set_ticks_per_spawn), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_ticks_per_spawn},
    {10, "spawn_flags", offsetof(HybridWorlds, spawn_flags), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_spawn_flags},
    {10, "set_spawn_flags", offsetof(HybridWorlds, set_spawn_flags), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_spawn_flags},
    {10, "bonus_chest", offsetof(HybridWorlds, bonus_chest), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_bonus_chest},
    {10, "game_event", offsetof(HybridWorlds, game_event), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_game_event},
    {10, "locate_structure", offsetof(HybridWorlds, locate_structure), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_locate_structure},
    {10, "dragon_fight", offsetof(HybridWorlds, dragon_fight), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_dragon_fight},
    {10, "dragon_fight_act", offsetof(HybridWorlds, dragon_fight_act), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_dragon_fight_act},
    {10, "locate_biome", offsetof(HybridWorlds, locate_biome), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_locate_biome},
    {10, "prop", offsetof(HybridWorlds, prop), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_prop},
    {10, "set_prop", offsetof(HybridWorlds, set_prop), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_prop},
    {10, "lightning_target", offsetof(HybridWorlds, lightning_target), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_lightning_target},
    {10, "plugin_data", offsetof(HybridWorlds, plugin_data), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_BYTES_OUT | CONF_F_SUBJECT_WORLD, conf_call_Worlds_plugin_data},
    {10, "set_plugin_data", offsetof(HybridWorlds, set_plugin_data), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_plugin_data},
    {10, "respawn_position", offsetof(HybridWorlds, respawn_position), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_respawn_position},
    {10, "poi", offsetof(HybridWorlds, poi), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Worlds_poi},
    {10, "clock", offsetof(HybridWorlds, clock), CONF_TIER_CORE, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_clock},
    {10, "set_clock", offsetof(HybridWorlds, set_clock), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_set_clock},
    {10, "structure_at", offsetof(HybridWorlds, structure_at), CONF_TIER_CORE, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Worlds_structure_at},
    {10, "particles", offsetof(HybridWorlds, particles), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_particles},
    {10, "play_sound", offsetof(HybridWorlds, play_sound), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Worlds_play_sound},
    {10, "plan_feature", offsetof(HybridWorlds, plan_feature), CONF_TIER_CORE, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Worlds_plan_feature},
    {10, "save_now", offsetof(HybridWorlds, save_now), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX | CONF_F_WORLD_IN, conf_call_Worlds_save_now},
    {10, "unload_now", offsetof(HybridWorlds, unload_now), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX | CONF_F_WORLD_IN, conf_call_Worlds_unload_now},
    {11, "parse_state", offsetof(HybridBlocks, parse_state), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Blocks_parse_state},
    {11, "state_text", offsetof(HybridBlocks, state_text), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_Blocks_state_text},
    {11, "state_type", offsetof(HybridBlocks, state_type), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Blocks_state_type},
    {11, "get", offsetof(HybridBlocks, get), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_get},
    {11, "set", offsetof(HybridBlocks, set), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set},
    {11, "get_box", offsetof(HybridBlocks, get_box), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_get_box},
    {11, "set_box", offsetof(HybridBlocks, set_box), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set_box},
    {11, "entity_nbt", offsetof(HybridBlocks, entity_nbt), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STR_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_entity_nbt},
    {11, "merge_entity_nbt", offsetof(HybridBlocks, merge_entity_nbt), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_merge_entity_nbt},
    {11, "biome", offsetof(HybridBlocks, biome), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_biome},
    {11, "set_biome", offsetof(HybridBlocks, set_biome), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set_biome},
    {11, "light", offsetof(HybridBlocks, light), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_light},
    {11, "destroy", offsetof(HybridBlocks, destroy), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STACK_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_destroy},
    {11, "drops", offsetof(HybridBlocks, drops), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STACK_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_drops},
    {11, "signal", offsetof(HybridBlocks, signal), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_signal},
    {11, "bone_meal", offsetof(HybridBlocks, bone_meal), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_bone_meal},
    {11, "tick_block", offsetof(HybridBlocks, tick_block), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_tick_block},
    {11, "can_survive", offsetof(HybridBlocks, can_survive), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_can_survive},
    {11, "ring_bell", offsetof(HybridBlocks, ring_bell), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_ring_bell},
    {11, "bell", offsetof(HybridBlocks, bell), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_bell},
    {11, "release_bees", offsetof(HybridBlocks, release_bees), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_release_bees},
    {11, "add_bee", offsetof(HybridBlocks, add_bee), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_add_bee},
    {11, "face_sturdy", offsetof(HybridBlocks, face_sturdy), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Blocks_face_sturdy},
    {11, "state_shape", offsetof(HybridBlocks, state_shape), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Blocks_state_shape},
    {11, "dispense", offsetof(HybridBlocks, dispense), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_dispense},
    {11, "stop_jukebox", offsetof(HybridBlocks, stop_jukebox), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_stop_jukebox},
    {11, "destroy_progress", offsetof(HybridBlocks, destroy_progress), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_destroy_progress},
    {11, "is_suffocating", offsetof(HybridBlocks, is_suffocating), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_is_suffocating},
    {11, "prop", offsetof(HybridBlocks, prop), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_prop},
    {11, "set_prop", offsetof(HybridBlocks, set_prop), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set_prop},
    {11, "act", offsetof(HybridBlocks, act), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_act},
    {11, "read_key", offsetof(HybridBlocks, read_key), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_read_key},
    {11, "heights", offsetof(HybridBlocks, heights), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_heights},
    {11, "data", offsetof(HybridBlocks, data), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_data},
    {11, "set_data", offsetof(HybridBlocks, set_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_set_data},
    {11, "remove_data", offsetof(HybridBlocks, remove_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_remove_data},
    {11, "data_keys", offsetof(HybridBlocks, data_keys), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_data_keys},
    {11, "entity_nbt_bytes", offsetof(HybridBlocks, entity_nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_BYTES_OUT | CONF_F_SUBJECT_WORLD, conf_call_Blocks_entity_nbt_bytes},
    {11, "merge_entity_nbt_bytes", offsetof(HybridBlocks, merge_entity_nbt_bytes), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_merge_entity_nbt_bytes},
    {11, "update_state", offsetof(HybridBlocks, update_state), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Blocks_update_state},
    {12, "state", offsetof(HybridChunks, state), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_state},
    {12, "load", offsetof(HybridChunks, load), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_load},
    {12, "set_force_loaded", offsetof(HybridChunks, set_force_loaded), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_set_force_loaded},
    {12, "set_ticket", offsetof(HybridChunks, set_ticket), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_set_ticket},
    {12, "capture", offsetof(HybridChunks, capture), CONF_TIER_EXTENSION, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_capture},
    {12, "capture_nbt", offsetof(HybridChunks, capture_nbt), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_BYTES_OUT, conf_call_Chunks_capture_nbt},
    {12, "read", offsetof(HybridChunks, read), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_read},
    {12, "write", offsetof(HybridChunks, write), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_write},
    {12, "read_queued", offsetof(HybridChunks, read_queued), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_WORLD_IN, conf_call_Chunks_read_queued},
    {12, "write_queued", offsetof(HybridChunks, write_queued), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_WORLD_IN, conf_call_Chunks_write_queued},
    {12, "request", offsetof(HybridChunks, request), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_WORLD_IN, conf_call_Chunks_request},
    {12, "unload", offsetof(HybridChunks, unload), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_unload},
    {12, "is_force_loaded", offsetof(HybridChunks, is_force_loaded), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_is_force_loaded},
    {12, "force_loaded", offsetof(HybridChunks, force_loaded), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Chunks_force_loaded},
    {12, "refresh", offsetof(HybridChunks, refresh), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_refresh},
    {12, "structures", offsetof(HybridChunks, structures), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Chunks_structures},
    {12, "set_inhabited_time", offsetof(HybridChunks, set_inhabited_time), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Chunks_set_inhabited_time},
    {12, "light", offsetof(HybridChunks, light), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_BYTES_OUT | CONF_F_SUBJECT_WORLD, conf_call_Chunks_light},
    {12, "loaded", offsetof(HybridChunks, loaded), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Chunks_loaded},
    {12, "capture_queued", offsetof(HybridChunks, capture_queued), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_WORLD_IN, conf_call_Chunks_capture_queued},
    {12, "release_capture", offsetof(HybridChunks, release_capture), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Chunks_release_capture},
    {13, "create", offsetof(HybridItems, create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Items_create},
    {13, "from_snbt", offsetof(HybridItems, from_snbt), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Items_from_snbt},
    {13, "to_snbt", offsetof(HybridItems, to_snbt), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_STR_OUT, conf_call_Items_to_snbt},
    {13, "from_nbt", offsetof(HybridItems, from_nbt), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Items_from_nbt},
    {13, "to_nbt", offsetof(HybridItems, to_nbt), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_BYTES_OUT, conf_call_Items_to_nbt},
    {13, "copy", offsetof(HybridItems, copy), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_copy},
    {13, "release", offsetof(HybridItems, release), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_release},
    {13, "kind", offsetof(HybridItems, kind), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_kind},
    {13, "count", offsetof(HybridItems, count), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_count},
    {13, "set_count", offsetof(HybridItems, set_count), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_set_count},
    {13, "same", offsetof(HybridItems, same), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_same},
    {13, "component", offsetof(HybridItems, component), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN | CONF_F_STR_OUT, conf_call_Items_component},
    {13, "set_component", offsetof(HybridItems, set_component), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Items_set_component},
    {13, "data", offsetof(HybridItems, data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN | CONF_F_LIST_OUT, conf_call_Items_data},
    {13, "set_data", offsetof(HybridItems, set_data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Items_set_data},
    {13, "remove_data", offsetof(HybridItems, remove_data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Items_remove_data},
    {13, "data_keys", offsetof(HybridItems, data_keys), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_LIST_OUT, conf_call_Items_data_keys},
    {13, "enchant_with_levels", offsetof(HybridItems, enchant_with_levels), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_enchant_with_levels},
    {13, "damage_item", offsetof(HybridItems, damage_item), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_damage_item},
    {13, "fuel_ticks", offsetof(HybridItems, fuel_ticks), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_fuel_ticks},
    {13, "components", offsetof(HybridItems, components), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN | CONF_F_BYTES_OUT, conf_call_Items_components},
    {13, "set_components", offsetof(HybridItems, set_components), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Items_set_components},
    {13, "reset_component", offsetof(HybridItems, reset_component), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Items_reset_component},
    {14, "slot", offsetof(HybridInventories, slot), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_slot},
    {14, "set_slot", offsetof(HybridInventories, set_slot), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN | CONF_F_STACK_IN, conf_call_Inventories_set_slot},
    {14, "give", offsetof(HybridInventories, give), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Inventories_give},
    {14, "open_menu", offsetof(HybridInventories, open_menu), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_open_menu},
    {14, "menu_slot", offsetof(HybridInventories, menu_slot), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_menu_slot},
    {14, "set_menu_slot", offsetof(HybridInventories, set_menu_slot), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Inventories_set_menu_slot},
    {14, "close_menu", offsetof(HybridInventories, close_menu), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_close_menu},
    {14, "create_container", offsetof(HybridInventories, create_container), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Inventories_create_container},
    {14, "release_container", offsetof(HybridInventories, release_container), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Inventories_release_container},
    {14, "container_slot", offsetof(HybridInventories, container_slot), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Inventories_container_slot},
    {14, "set_container_slot", offsetof(HybridInventories, set_container_slot), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STACK_IN, conf_call_Inventories_set_container_slot},
    {14, "container_version", offsetof(HybridInventories, container_version), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Inventories_container_version},
    {14, "set_menu_title", offsetof(HybridInventories, set_menu_title), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_set_menu_title},
    {14, "menu_cursor", offsetof(HybridInventories, menu_cursor), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_menu_cursor},
    {14, "set_menu_cursor", offsetof(HybridInventories, set_menu_cursor), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_Inventories_set_menu_cursor},
    {14, "menu_data", offsetof(HybridInventories, menu_data), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_menu_data},
    {14, "set_menu_data", offsetof(HybridInventories, set_menu_data), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_menu_data},
    {14, "anvil_text", offsetof(HybridInventories, anvil_text), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Inventories_anvil_text},
    {14, "anvil", offsetof(HybridInventories, anvil), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_anvil},
    {14, "set_anvil", offsetof(HybridInventories, set_anvil), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_anvil},
    {14, "menu_recipe", offsetof(HybridInventories, menu_recipe), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_menu_recipe},
    {14, "merchant", offsetof(HybridInventories, merchant), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_merchant},
    {14, "menu_offers", offsetof(HybridInventories, menu_offers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_OUT, conf_call_Inventories_menu_offers},
    {14, "broadcast_changes", offsetof(HybridInventories, broadcast_changes), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_broadcast_changes},
    {14, "move_slot", offsetof(HybridInventories, move_slot), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_move_slot},
    {14, "swap_slots", offsetof(HybridInventories, swap_slots), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_swap_slots},
    {14, "take_into", offsetof(HybridInventories, take_into), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Inventories_take_into},
    {14, "holder_size", offsetof(HybridInventories, holder_size), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_holder_size},
    {14, "slots", offsetof(HybridInventories, slots), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX, conf_call_Inventories_slots},
    {14, "set_slots", offsetof(HybridInventories, set_slots), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_slots},
    {14, "offers", offsetof(HybridInventories, offers), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Inventories_offers},
    {14, "set_offers", offsetof(HybridInventories, set_offers), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_Inventories_set_offers},
    {15, "identity", offsetof(HybridMenuTargets, identity), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_MenuTargets_identity},
    {15, "open_target", offsetof(HybridMenuTargets, open_target), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_MenuTargets_open_target},
    {15, "close_target", offsetof(HybridMenuTargets, close_target), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_MenuTargets_close_target},
    {15, "open_remote", offsetof(HybridMenuTargets, open_remote), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_CTX | CONF_F_STR_IN, conf_call_MenuTargets_open_remote},
    {15, "close_remote", offsetof(HybridMenuTargets, close_remote), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_CTX, conf_call_MenuTargets_close_remote},
    {16, "track", offsetof(HybridMenuStorage, track), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_MenuStorage_track},
    {16, "deposits", offsetof(HybridMenuStorage, deposits), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_OUT, conf_call_MenuStorage_deposits},
    {16, "attach", offsetof(HybridMenuStorage, attach), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX, conf_call_MenuStorage_attach},
    {16, "restore", offsetof(HybridMenuStorage, restore), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_MenuStorage_restore},
    {16, "restore_saved", offsetof(HybridMenuStorage, restore_saved), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STACK_IN, conf_call_MenuStorage_restore_saved},
    {17, "list", offsetof(HybridRecipes, list), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Recipes_list},
    {17, "info", offsetof(HybridRecipes, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Recipes_info},
    {17, "add", offsetof(HybridRecipes, add), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Recipes_add},
    {17, "remove", offsetof(HybridRecipes, remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Recipes_remove},
    {17, "discover", offsetof(HybridRecipes, discover), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_STR_IN, conf_call_Recipes_discover},
    {17, "discovered", offsetof(HybridRecipes, discovered), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_LIST_OUT, conf_call_Recipes_discovered},
    {17, "clear", offsetof(HybridRecipes, clear), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Recipes_clear},
    {17, "craft", offsetof(HybridRecipes, craft), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Recipes_craft},
    {17, "craft_recipe", offsetof(HybridRecipes, craft_recipe), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_STR_OUT | CONF_F_SUBJECT_WORLD, conf_call_Recipes_craft_recipe},
    {18, "list", offsetof(HybridAdvancements, list), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Advancements_list},
    {18, "info", offsetof(HybridAdvancements, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Advancements_info},
    {18, "progress", offsetof(HybridAdvancements, progress), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_STR_IN | CONF_F_LIST_OUT, conf_call_Advancements_progress},
    {18, "load", offsetof(HybridAdvancements, load), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Advancements_load},
    {18, "remove", offsetof(HybridAdvancements, remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Advancements_remove},
    {18, "toast", offsetof(HybridAdvancements, toast), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Advancements_toast},
    {19, "schedule", offsetof(HybridScheduler, schedule), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Scheduler_schedule},
    {19, "cancel", offsetof(HybridScheduler, cancel), CONF_TIER_CORE, CONF_OWNER_HOST, 0, conf_call_Scheduler_cancel},
    {19, "current", offsetof(HybridScheduler, current), CONF_TIER_CORE, CONF_OWNER_HOST, CONF_F_CTX, conf_call_Scheduler_current},
    {19, "of_entity", offsetof(HybridScheduler, of_entity), CONF_TIER_CORE, CONF_OWNER_GLOBAL, 0, conf_call_Scheduler_of_entity},
    {20, "subscribe", offsetof(HybridNetwork, subscribe), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_subscribe},
    {20, "unsubscribe", offsetof(HybridNetwork, unsubscribe), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_unsubscribe},
    {20, "packet_id", offsetof(HybridNetwork, packet_id), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Network_packet_id},
    {20, "packet_name", offsetof(HybridNetwork, packet_name), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_OUT, conf_call_Network_packet_name},
    {20, "protocol_version", offsetof(HybridNetwork, protocol_version), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_protocol_version},
    {20, "send", offsetof(HybridNetwork, send), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_send},
    {20, "receive", offsetof(HybridNetwork, receive), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_receive},
    {20, "register_channel", offsetof(HybridNetwork, register_channel), CONF_TIER_COMMON, CONF_OWNER_HOST, CONF_F_STR_IN, conf_call_Network_register_channel},
    {20, "send_plugin_message", offsetof(HybridNetwork, send_plugin_message), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Network_send_plugin_message},
    {20, "subscribe_transactions", offsetof(HybridNetwork, subscribe_transactions), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_subscribe_transactions},
    {20, "unsubscribe_transactions", offsetof(HybridNetwork, unsubscribe_transactions), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_unsubscribe_transactions},
    {20, "send_transaction", offsetof(HybridNetwork, send_transaction), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Network_send_transaction},
    {20, "send_connection", offsetof(HybridNetwork, send_connection), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_send_connection},
    {20, "receive_connection", offsetof(HybridNetwork, receive_connection), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_receive_connection},
    {20, "hold_configuration", offsetof(HybridNetwork, hold_configuration), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_hold_configuration},
    {20, "release_configuration", offsetof(HybridNetwork, release_configuration), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_release_configuration},
    {20, "reconfigure", offsetof(HybridNetwork, reconfigure), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Network_reconfigure},
    {20, "set_login_profile", offsetof(HybridNetwork, set_login_profile), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Network_set_login_profile},
    {21, "generator", offsetof(HybridSlots, generator), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_generator},
    {21, "populator", offsetof(HybridSlots, populator), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_populator},
    {21, "permissions", offsetof(HybridSlots, permissions), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_permissions},
    {21, "player_data", offsetof(HybridSlots, player_data), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_player_data},
    {21, "permissions_with_location", offsetof(HybridSlots, permissions_with_location), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Slots_permissions_with_location},
    {22, "set_hosted", offsetof(HybridHosting, set_hosted), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_set_hosted},
    {22, "vanilla_server_jar", offsetof(HybridHosting, vanilla_server_jar), CONF_TIER_EXTENSION, CONF_OWNER_HOST, CONF_F_STR_OUT, conf_call_Hosting_vanilla_server_jar},
    {22, "reserve_entity_ids", offsetof(HybridHosting, reserve_entity_ids), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Hosting_reserve_entity_ids},
    {22, "add_child", offsetof(HybridHosting, add_child), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_add_child},
    {22, "remove_child", offsetof(HybridHosting, remove_child), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_remove_child},
    {22, "set_child_state", offsetof(HybridHosting, set_child_state), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_set_child_state},
    {22, "set_hang_report", offsetof(HybridHosting, set_hang_report), CONF_TIER_EXTENSION, CONF_OWNER_HOST, 0, conf_call_Hosting_set_hang_report},
    {23, "player", offsetof(HybridBedrock, player), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Bedrock_player},
    {23, "send_form", offsetof(HybridBedrock, send_form), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Bedrock_send_form},
    {24, "roll", offsetof(HybridLoot, roll), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Loot_roll},
    {25, "list", offsetof(HybridRaids, list), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Raids_list},
    {25, "raiders", offsetof(HybridRaids, raiders), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Raids_raiders},
    {25, "heroes", offsetof(HybridRaids, heroes), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_LIST_OUT | CONF_F_SUBJECT_WORLD, conf_call_Raids_heroes},
    {25, "set_bad_omen", offsetof(HybridRaids, set_bad_omen), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Raids_set_bad_omen},
    {26, "info", offsetof(HybridMaps, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_info},
    {26, "set_info", offsetof(HybridMaps, set_info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_set_info},
    {26, "create", offsetof(HybridMaps, create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_create},
    {26, "colors", offsetof(HybridMaps, colors), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_colors},
    {26, "holders", offsetof(HybridMaps, holders), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_LIST_OUT, conf_call_Maps_holders},
    {26, "set_plugin_drawn", offsetof(HybridMaps, set_plugin_drawn), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Maps_set_plugin_drawn},
    {27, "transform", offsetof(HybridWorldgen, transform), CONF_TIER_COMMON, CONF_OWNER_HOST, 0, conf_call_Worldgen_transform},
    {28, "bar_create", offsetof(HybridClient, bar_create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_bar_create},
    {28, "bar_set", offsetof(HybridClient, bar_set), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_bar_set},
    {28, "bar_show", offsetof(HybridClient, bar_show), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_bar_show},
    {28, "bar_release", offsetof(HybridClient, bar_release), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_bar_release},
    {28, "board_create", offsetof(HybridClient, board_create), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_create},
    {28, "board_objective", offsetof(HybridClient, board_objective), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_objective},
    {28, "board_objective_remove", offsetof(HybridClient, board_objective_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_objective_remove},
    {28, "board_display", offsetof(HybridClient, board_display), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_display},
    {28, "board_score", offsetof(HybridClient, board_score), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_score},
    {28, "board_score_reset", offsetof(HybridClient, board_score_reset), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_score_reset},
    {28, "board_team", offsetof(HybridClient, board_team), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_team},
    {28, "board_team_remove", offsetof(HybridClient, board_team_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_team_remove},
    {28, "board_team_members", offsetof(HybridClient, board_team_members), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_board_team_members},
    {28, "board_show", offsetof(HybridClient, board_show), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_show},
    {28, "board_release", offsetof(HybridClient, board_release), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_board_release},
    {28, "set_border", offsetof(HybridClient, set_border), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_set_border},
    {28, "animate", offsetof(HybridClient, animate), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_animate},
    {28, "block_damage", offsetof(HybridClient, block_damage), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Client_block_damage},
    {28, "level_event", offsetof(HybridClient, level_event), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Client_level_event},
    {28, "show_health", offsetof(HybridClient, show_health), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_health},
    {28, "show_experience", offsetof(HybridClient, show_experience), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_experience},
    {28, "show_effect", offsetof(HybridClient, show_effect), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_effect},
    {28, "hide_effect", offsetof(HybridClient, hide_effect), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_hide_effect},
    {28, "camera", offsetof(HybridClient, camera), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_camera},
    {28, "clear_title", offsetof(HybridClient, clear_title), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_clear_title},
    {28, "show_screen", offsetof(HybridClient, show_screen), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_screen},
    {28, "look_at", offsetof(HybridClient, look_at), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_look_at},
    {28, "show_op_level", offsetof(HybridClient, show_op_level), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_op_level},
    {28, "show_block_entity", offsetof(HybridClient, show_block_entity), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_show_block_entity},
    {28, "fake_spawn", offsetof(HybridClient, fake_spawn), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_spawn},
    {28, "fake_move", offsetof(HybridClient, fake_move), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_move},
    {28, "fake_data", offsetof(HybridClient, fake_data), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_data},
    {28, "fake_equipment", offsetof(HybridClient, fake_equipment), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_equipment},
    {28, "fake_show", offsetof(HybridClient, fake_show), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_show},
    {28, "fake_remove", offsetof(HybridClient, fake_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_fake_remove},
    {28, "tab_entry", offsetof(HybridClient, tab_entry), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_tab_entry},
    {28, "tab_remove", offsetof(HybridClient, tab_remove), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_tab_remove},
    {28, "tab_listed", offsetof(HybridClient, tab_listed), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_tab_listed},
    {28, "map_update", offsetof(HybridClient, map_update), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_map_update},
    {28, "store_cookie", offsetof(HybridClient, store_cookie), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_store_cookie},
    {28, "server_links", offsetof(HybridClient, server_links), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_server_links},
    {28, "chat_completions", offsetof(HybridClient, chat_completions), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Client_chat_completions},
    {28, "request_cookie", offsetof(HybridClient, request_cookie), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Client_request_cookie},
    {29, "load", offsetof(HybridStructures, load), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Structures_load},
    {29, "save", offsetof(HybridStructures, save), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_BYTES_OUT, conf_call_Structures_save},
    {29, "find", offsetof(HybridStructures, find), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Structures_find},
    {29, "capture", offsetof(HybridStructures, capture), CONF_TIER_COMMON, CONF_OWNER_READ, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Structures_capture},
    {29, "place", offsetof(HybridStructures, place), CONF_TIER_COMMON, CONF_OWNER_WRITE, CONF_F_CTX | CONF_F_WORLD_IN | CONF_F_SUBJECT_WORLD, conf_call_Structures_place},
    {29, "info", offsetof(HybridStructures, info), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Structures_info},
    {29, "release", offsetof(HybridStructures, release), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, 0, conf_call_Structures_release},
    {29, "store", offsetof(HybridStructures, store), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Structures_store},
    {29, "forget", offsetof(HybridStructures, forget), CONF_TIER_COMMON, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Structures_forget},
    {30, "world", offsetof(HybridTrim, world), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN, conf_call_Trim_world},
    {30, "generator", offsetof(HybridTrim, generator), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Trim_generator},
    {30, "dimension", offsetof(HybridTrim, dimension), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Trim_dimension},
    {30, "regions", offsetof(HybridTrim, regions), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Trim_regions},
    {30, "scan_region", offsetof(HybridTrim, scan_region), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Trim_scan_region},
    {30, "places", offsetof(HybridTrim, places), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Trim_places},
    {30, "poi_places", offsetof(HybridTrim, poi_places), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_LIST_OUT, conf_call_Trim_poi_places},
    {30, "run_create", offsetof(HybridTrim, run_create), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Trim_run_create},
    {30, "runs", offsetof(HybridTrim, runs), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_WORLD_IN | CONF_F_STR_OUT, conf_call_Trim_runs},
    {30, "run_info", offsetof(HybridTrim, run_info), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_run_info},
    {30, "run_read", offsetof(HybridTrim, run_read), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN | CONF_F_BYTES_OUT, conf_call_Trim_run_read},
    {30, "run_write", offsetof(HybridTrim, run_write), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_run_write},
    {30, "run_remove", offsetof(HybridTrim, run_remove), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_run_remove},
    {30, "remove", offsetof(HybridTrim, remove), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_remove},
    {30, "undo_files", offsetof(HybridTrim, undo_files), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_undo_files},
    {30, "restore", offsetof(HybridTrim, restore), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN | CONF_F_WORLD_IN, conf_call_Trim_restore},
    {30, "backup", offsetof(HybridTrim, backup), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, CONF_F_STR_IN, conf_call_Trim_backup},
    {30, "busy", offsetof(HybridTrim, busy), CONF_TIER_EXTENSION, CONF_OWNER_GLOBAL, 0, conf_call_Trim_busy},
};
