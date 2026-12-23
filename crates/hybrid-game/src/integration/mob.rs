use crate::actions::{
    Game, MobActions, MobAnimal, MobBoss, MobBrainy, MobCombat, MobCompanion, MobFamily,
    MobIllager, MobKinds, MobLiving, MobMissile, MobMount, MobNbt, MobProjectile, MobShear,
    MobUndead, MobVillage, MobWildlife, Spawn,
};
use crate::contact_blocks::{BlockFacts, FluidContact};
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob_kind::Kind;
use crate::output::{Effect, GameEventContext};
use crate::physics::Blocks;
use crate::rules::Difficulty;
use crate::seeds::Seeds;
use crate::spawn_data::{ExtraMob, SpawnReason, SpawnTable};
use crate::state::callback::Tick;
use crate::state::context::{EnchantWorld, Env, MobContext};
use crate::state::damage::Attackers;
use crate::state::damage::{DamageSource, DamageTypes};
use crate::state::effect::cloud::CloudData;
use crate::state::environment::Environment;
use crate::state::experience_orb::ExperienceOrbData;
use crate::state::game_event::EntityListener;
use crate::state::minecart::MinecartData;
use crate::state::mob::boss::special::SpecialData;
use crate::state::mob::entity_nbt::{LoadedEntity, LoadedMob, NbtAttribute};
use crate::state::mob::fam::mount::copper_golem::CopperGolem;
use crate::state::mob::fam::mount::creaking::Creaking;
use crate::state::mob::missile::{HitWhat, MissileData, MissileKind};
use crate::state::mob::projectile::{ArrowData, BubbleDrag};
use crate::state::motion::{Currents, LeashRef};
use crate::state::survival::combat::AttackerName;
use crate::state::vehicle::BoatData;
use crate::state::{Entities, Level, MobData, PlayerData};
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::entity::EntityTypeId;
use hybrid_data::fluid::FluidState;
use hybrid_data::tags::BlockTag;
use hybrid_gamedata::GameData;
use hybrid_gamedata::enchant::EnchantContext;
use hybrid_gamedata::predicate::EntityTags;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_protocol::text::Component;
use hybrid_world::entity::{Dimensions, EntityId, EntityRef, NetworkIds, Rotation};

impl MobActions for Game {
    #[inline(always)]
    fn damage_context<'a>(
        world: &'a EnchantWorld<'a>,
        data: Option<&GameData>,
        types: &'a DamageTypes,
        tags: &'a dyn EntityTags,
        victim: EntityId,
        source: &DamageSource,
    ) -> EnchantContext<'a> {
        crate::mob::attack::damage_context(world, data, types, tags, victim, source)
    }
    #[inline(always)]
    fn baby_start_age(kind: Kind) -> i32 {
        crate::mob::age_lock::baby_start_age(kind)
    }
    #[inline(always)]
    fn atan2_deg(y: f64, x: f64) -> f64 {
        crate::mob::atan2_deg(y, x)
    }
    #[inline(always)]
    fn aim_deflect(
        ents: &mut Entities,
        target: EntityId,
        by: Option<EntityId>,
        owner: Option<EntityId>,
    ) -> bool {
        crate::mob::attack::aim_deflect(ents, target, by, owner)
    }
    #[inline(always)]
    fn burning_ticks(ticks: i32, burning_time: f64) -> i32 {
        crate::mob::attack::burning_ticks(ticks, burning_time)
    }
    #[inline(always)]
    fn player_attribute(
        ents: &Entities,
        player: EntityId,
        name: &str,
        base: f64,
        min: f64,
        max: f64,
    ) -> f64 {
        crate::mob::attack::player_attribute(ents, player, name, base, min, max)
    }
    #[inline(always)]
    fn player_data_attribute(p: &PlayerData, name: &str, base: f64, min: f64, max: f64) -> f64 {
        crate::mob::attack::player_data_attribute(p, name, base, min, max)
    }
    #[inline(always)]
    fn is_angry(m: &MobData, game_time: i64) -> bool {
        crate::mob::common::is_angry(m, game_time)
    }
    #[inline(always)]
    fn target_anger_on_load(ents: &mut Entities, id: EntityId) {
        crate::mob::target_anger_on_load(ents, id);
    }
    #[inline(always)]
    fn constructor_y_rot(seed: i64) -> f32 {
        crate::mob::constructor_y_rot(seed)
    }
    #[inline(always)]
    fn entity_nbt_read_attributes(kind: EntityTypeId, tag: Option<&Tag>) -> Vec<NbtAttribute> {
        crate::mob::entity_nbt::read_attributes(kind, tag)
    }
    #[inline(always)]
    fn attribute(
        data: Option<&GameData>,
        m: &MobData,
        name: &str,
        base: f64,
        min: f64,
        max: f64,
    ) -> f64 {
        crate::mob::equipment::attribute(data, m, name, base, min, max)
    }
    #[inline(always)]
    fn eye_height(mob: &MobData) -> f64 {
        crate::mob::eye_height(mob)
    }
    #[inline(always)]
    fn valid_for_others(ents: &Entities, id: EntityId) -> bool {
        crate::mob::goals::valid_for_others(ents, id)
    }
    #[inline(always)]
    fn mob_has_target(ents: &Entities, difficulty: Difficulty, id: EntityId) -> bool {
        crate::mob::goals::has_target(ents, difficulty, id)
    }
    #[inline(always)]
    fn can_spawn_golem(level: &Level, top: BlockPos) -> bool {
        crate::mob::golem_build::can_spawn_golem(level, top)
    }
    #[inline(always)]
    fn pumpkin_on_place(
        level: &mut Level,
        state: BlockState,
        pos: BlockPos,
        old: BlockState,
        moved_by_piston: bool,
    ) {
        crate::mob::golem_build::pumpkin_on_place(level, state, pos, old, moved_by_piston);
    }
    #[inline(always)]
    fn entity_component(ents: &Entities, id: EntityId, cid: u16) -> Option<Box<[u8]>> {
        crate::mob::entity_component(ents, id, cid)
    }
    #[inline(always)]
    fn class_components(ents: &Entities, id: EntityId) -> Vec<(&'static str, Tag)> {
        crate::mob::class_components(ents, id)
    }
    #[inline(always)]
    fn block_shape_changed(level: &mut Level, pos: BlockPos) {
        crate::mob::nav::block_shape_changed(level, pos);
    }
    #[inline(always)]
    fn shear_off_all_leash_connections(
        ents: &mut Entities,
        env: &mut Env<'_>,
        id: EntityId,
        player: Option<EntityId>,
    ) -> bool {
        crate::mob::tame::shear_off_all_leash_connections(ents, env, id, player)
    }
    #[inline(always)]
    fn mob_view_vector(x_rot: f32, y_rot: f32) -> Vec3 {
        crate::mob::view_vector(x_rot, y_rot)
    }
}

impl MobAnimal for Game {
    #[inline(always)]
    fn can_use_slot(m: &MobData, slot: EquipmentSlot) -> bool {
        crate::mob::can_use_slot(m, slot)
    }
    #[inline(always)]
    fn spawn_egg_type(stack: &ItemStack) -> Option<EntityTypeId> {
        crate::mob::animal::spawn_egg_type(stack)
    }
    #[inline(always)]
    fn spawn_entity_from_item(
        level: &mut Level,
        ty: EntityTypeId,
        stack: &ItemStack,
        pos: BlockPos,
        reason: SpawnReason,
        try_move_down: bool,
        op: bool,
    ) -> Option<EntityId> {
        crate::mob::animal::spawn_entity_from_item(level, ty, stack, pos, reason, try_move_down, op)
    }
    #[inline(always)]
    fn spawn_from_item(
        level: &mut Level,
        kind: Kind,
        stack: &ItemStack,
        pos: BlockPos,
        reason: SpawnReason,
        try_move_down: bool,
        moved_up: bool,
    ) -> Option<EntityId> {
        crate::mob::animal::spawn_from_item(
            level,
            kind,
            stack,
            pos,
            reason,
            try_move_down,
            moved_up,
        )
    }
}

impl MobBoss for Game {
    #[inline(always)]
    fn apply_darkness_around(
        data: Option<&GameData>,
        ents: &mut Entities,
        env: Option<&Env<'_>>,
        position: Vec3,
        source: Option<EntityId>,
        radius: f64,
    ) {
        crate::mob::boss::warden::apply_darkness_around(data, ents, env, position, source, radius);
    }
    #[inline(always)]
    fn warden_handle_game_event(
        level: &mut Level,
        id: EntityId,
        event: u16,
        context: GameEventContext,
        source: Vec3,
    ) {
        crate::mob::boss::warden::handle_game_event(level, id, event, context, source);
    }
    #[inline(always)]
    fn is_digging_or_emerging(ents: &Entities, id: EntityId) -> bool {
        crate::mob::boss::warden::is_digging_or_emerging(ents, id)
    }
    #[inline(always)]
    fn listener_eye_height(level: &Level, id: EntityId) -> Option<f64> {
        crate::mob::boss::warden::listener_eye_height(level, id)
    }
    #[inline(always)]
    fn try_spawn_triggered(
        level: &mut Level,
        start: BlockPos,
        attempts: i32,
        range_xz: i32,
        range_y: i32,
    ) -> bool {
        crate::mob::boss::warden::try_spawn_triggered(level, start, attempts, range_xz, range_y)
    }
    #[inline(always)]
    fn can_spawn_mob(level: &Level, pos: BlockPos, difficulty: Difficulty) -> bool {
        crate::mob::boss::wither::can_spawn_mob(level, pos, difficulty)
    }
    #[inline(always)]
    fn check_spawn(
        level: &mut Level,
        pos: BlockPos,
        difficulty: Difficulty,
        seed: i64,
    ) -> Option<EntityId> {
        crate::mob::boss::wither::check_spawn(level, pos, difficulty, seed)
    }
    #[inline(always)]
    fn skull_block_resistance(dangerous: bool, state: BlockState, resistance: f32) -> f32 {
        crate::mob::boss::wither::skull_block_resistance(dangerous, state, resistance)
    }
}

impl MobBrainy for Game {
    #[inline(always)]
    fn dispense_brush(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        brush: &ItemStack,
    ) -> bool {
        crate::mob::fam::brainy::armadillo::dispense_brush(level, ents, env, cx, id, brush)
    }
}

impl MobCombat for Game {
    #[inline(always)]
    fn combat_hurt(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        target: EntityId,
        source: DamageSource,
        amount: f32,
    ) -> bool {
        crate::mob::combat::hurt(level, ents, env, cx, target, source, amount)
    }
    #[inline(always)]
    fn knockback(
        velocity: Vec3,
        on_ground: bool,
        power: f64,
        xd: f64,
        zd: f64,
        resistance: f64,
        random: &mut LegacyRandom,
    ) -> Option<Vec3> {
        crate::mob::combat::knockback(velocity, on_ground, power, xd, zd, resistance, random)
    }
    #[inline(always)]
    fn attacker_name(ents: &Entities, env: &Env<'_>, id: EntityId) -> Option<AttackerName> {
        crate::mob::combat::attacker_name(ents, env, id)
    }
    #[inline(always)]
    fn attackers(
        data: Option<&GameData>,
        ents: &Entities,
        target: EntityId,
        source: &DamageSource,
    ) -> Option<Box<Attackers>> {
        crate::mob::attack::attackers(data, ents, target, source)
    }
    #[inline(always)]
    fn custom_named_item(stack: &ItemStack) -> Option<Component> {
        crate::mob::combat::custom_named_item(stack)
    }
}

impl MobCompanion for Game {
    #[inline(always)]
    fn dispense_chest(ents: &mut Entities, id: EntityId) -> Option<&'static str> {
        crate::mob::fam::companion::horse::dispense_chest(ents, id)
    }
    #[inline(always)]
    fn parrot_ambient(difficulty: Difficulty, random: &mut impl RandomSource) -> &'static str {
        crate::mob::fam::companion::parrot::ambient(difficulty, random)
    }
    #[inline(always)]
    fn imitation(
        ents: &Entities,
        area: &Aabb,
        random: &mut impl RandomSource,
        ids: &mut Vec<EntityId>,
    ) -> Option<(&'static str, f32)> {
        crate::mob::fam::companion::parrot::imitation(ents, area, random, ids)
    }
}

impl MobFamily for Game {
    #[inline(always)]
    fn mob_sound_volume(m: &MobData) -> f32 {
        crate::mob::fam::mob_sound_volume(m)
    }
}

impl MobIllager for Game {
    #[inline(always)]
    fn is_ominous_banner(data: Option<&GameData>, stack: &ItemStack) -> bool {
        crate::mob::fam::illager::raider::is_ominous_banner(data, stack)
    }
    #[inline(always)]
    fn illager_st(m: &MobData) -> &crate::state::mob::fam::illager::State {
        crate::mob::fam::illager::st(m)
    }
}

impl MobKinds for Game {
    #[inline(always)]
    fn ambient_sound(data: Option<&GameData>, m: &mut MobData) -> Option<&'static str> {
        crate::mob::kinds::ambient_sound(data, m)
    }
    #[inline(always)]
    fn death_sound(data: Option<&GameData>, m: &MobData) -> &'static str {
        crate::mob::kinds::death_sound(data, m)
    }
    #[inline(always)]
    fn mob_dimensions(m: &MobData) -> Dimensions {
        crate::mob::mob_dimensions(m)
    }
    #[inline(always)]
    fn walk_target_value(kind: Kind, level: &Level, env: &Environment, pos: BlockPos) -> f64 {
        crate::mob::kinds::walk_target_value(kind, level, env, pos)
    }
}

impl MobLiving for Game {
    #[inline(always)]
    fn freeze_for_ticks(t: &mut Tick<'_, '_>, ticks: i32) {
        crate::mob::living::freeze_for_ticks(t, ticks);
    }
    #[inline(always)]
    fn apply_fluid_impulse(old: Vec3, impulse: Vec3) -> Vec3 {
        crate::mob::living::apply_fluid_impulse(old, impulse)
    }
    #[inline(always)]
    fn fluid_currents(
        level: &Level,
        facts: &BlockFacts,
        aabb: Aabb,
        eye: Vec3,
    ) -> (FluidContact, Currents) {
        crate::mob::living::fluid_currents(level, facts, aabb, eye)
    }
    #[inline(always)]
    fn fluid_flow(
        level: &dyn Blocks,
        facts: &BlockFacts,
        pos: BlockPos,
        fluid: FluidState,
        water: bool,
    ) -> Vec3 {
        crate::mob::living::fluid_flow(level, facts, pos, fluid, water)
    }
    #[inline(always)]
    fn regain(t: &mut Tick<'_, '_>, id: EntityId, amount: f32, reason: u32) -> Option<f32> {
        crate::mob::living::regain(t, id, amount, reason)
    }
    #[inline(always)]
    fn move_by_piston(t: &mut Tick<'_, '_>, delta: Vec3) {
        crate::mob::living::move_by_piston(t, delta);
    }
    #[inline(always)]
    fn move_self(t: &mut Tick<'_, '_>, delta: Vec3) {
        crate::mob::living::move_self(t, delta);
    }
    #[inline(always)]
    fn render_invisible(state: BlockState) -> bool {
        crate::mob::living::render_invisible(state)
    }
    #[inline(always)]
    fn lava_motion(v: Vec3, gravity: f64, falling: bool, shallow: bool, sprinting: bool) -> Vec3 {
        crate::mob::living::lava_motion(v, gravity, falling, shallow, sprinting)
    }
}

impl MobMissile for Game {
    #[inline(always)]
    fn hit_block(
        level: &Level,
        cx: &mut MobContext,
        projectile: EntityId,
        block: BlockPos,
        at: Vec3,
    ) {
        crate::mob::missile::hit_block(level, cx, projectile, block, at);
    }
    #[inline(always)]
    fn hit_event(
        level: &Level,
        ents: &Entities,
        projectile: EntityId,
        shooter: Option<EntityId>,
        hit: HitWhat,
    ) -> bool {
        crate::mob::missile::hit_event(level, ents, projectile, shooter, hit)
    }
    #[inline(always)]
    fn land_event(
        out: &mut Vec<Effect>,
        level: &Level,
        projectile: EntityId,
        owner: Option<EntityId>,
        block: Option<BlockPos>,
        at: Vec3,
    ) {
        crate::mob::missile::land_event(out, level, projectile, owner, block, at);
    }
    #[inline(always)]
    fn missile_load(
        seeds: &Seeds,
        data: Option<&GameData>,
        tag: &Compound,
    ) -> Option<(LoadedEntity, MissileData)> {
        crate::mob::missile::load(seeds, data, tag)
    }
    #[inline(always)]
    fn resolve_owner(
        ents: &Entities,
        owner: Option<EntityId>,
        uuid: Option<u128>,
    ) -> Option<EntityId> {
        crate::mob::resolve_owner(ents, owner, uuid)
    }
    #[inline(always)]
    fn missile_save(core: &EntityRef<'_>, d: &MissileData, owner: Option<u128>) -> Compound {
        crate::mob::missile::save(core, d, owner)
    }
    #[inline(always)]
    fn shoot_event(out: &mut Vec<Effect>, pos: Vec3, owner: Option<EntityId>) {
        crate::mob::missile::shoot_event(out, pos, owner);
    }
    #[inline(always)]
    fn missile_spawn(
        ents: &mut Entities,
        network_ids: &NetworkIds,
        uuid: u128,
        pos: Vec3,
        velocity: Vec3,
        rot: Rotation,
        data: MissileData,
    ) -> EntityId {
        crate::mob::missile::spawn(ents, network_ids, uuid, pos, velocity, rot, data)
    }
}

impl MobMount for Game {
    #[inline(always)]
    fn allay_handle_game_event(
        level: &mut Level,
        id: EntityId,
        kind: EntityListener,
        event: u16,
        context: GameEventContext,
        source: Vec3,
    ) {
        crate::mob::fam::mount::allay::handle_game_event(level, id, kind, event, context, source);
    }
    #[inline(always)]
    fn golem(m: &MobData) -> CopperGolem {
        crate::mob::fam::mount::copper_golem::golem(m)
    }
    #[inline(always)]
    fn creaking_mut(m: &mut MobData) -> &mut Creaking {
        crate::mob::fam::mount::creaking::creaking_mut(m)
    }
    #[inline(always)]
    fn set_transient(m: &mut MobData, pos: BlockPos) {
        crate::mob::fam::mount::creaking::set_transient(m, pos);
    }
    #[inline(always)]
    fn new_ghastling(seed: i64) -> MobData {
        crate::mob::fam::mount::ghast::new_ghastling(seed)
    }
    #[inline(always)]
    fn on_still_timeout(m: &MobData) -> bool {
        crate::mob::fam::mount::ghast::on_still_timeout(m)
    }
    #[inline(always)]
    fn new_charge(kind: MissileKind) -> MissileData {
        crate::mob::fam::mount::wind::new_charge(kind)
    }
}

impl MobNbt for Game {
    #[inline(always)]
    fn load_arrow(
        seeds: &Seeds,
        tag: &Compound,
        seed: Option<i64>,
    ) -> Option<(LoadedEntity, ArrowData)> {
        crate::mob::nbt::load_arrow(seeds, tag, seed)
    }
    #[inline(always)]
    fn load_boat(tag: &Compound, seed: i64) -> Option<(LoadedEntity, BoatData)> {
        crate::mob::nbt::load_boat(tag, seed)
    }
    #[inline(always)]
    fn load_cloud(tag: &Compound) -> Option<(Vec3, u128, CloudData)> {
        crate::mob::nbt::load_cloud(tag)
    }
    #[inline(always)]
    fn load_minecart(tag: &Compound, seed: i64) -> Option<(LoadedEntity, MinecartData)> {
        crate::mob::nbt::load_minecart(tag, seed)
    }
    #[inline(always)]
    fn load_mob(tag: &Compound, seed: i64) -> Option<LoadedMob> {
        crate::mob::load_mob(tag, seed)
    }
    #[inline(always)]
    fn load_orb(seeds: &Seeds, tag: &Compound) -> Option<(Vec3, Vec3, u128, ExperienceOrbData)> {
        crate::mob::nbt::load_orb(seeds, tag)
    }
    #[inline(always)]
    fn load_special(
        tag: &Compound,
        seed: i64,
    ) -> Option<(EntityTypeId, Vec3, Vec3, Rotation, u128, SpecialData)> {
        crate::mob::nbt::load_special(tag, seed)
    }
    #[inline(always)]
    fn save_arrow(core: &EntityRef<'_>, a: &ArrowData, owner: Option<u128>) -> Compound {
        crate::mob::nbt::save_arrow(core, a, owner)
    }
    #[inline(always)]
    fn save_boat(core: &EntityRef<'_>, b: &BoatData, leash: Option<LeashRef>) -> Compound {
        crate::mob::nbt::save_boat(core, b, leash)
    }
    #[inline(always)]
    fn save_cloud(core: &EntityRef<'_>, data: &CloudData) -> Compound {
        crate::mob::nbt::save_cloud(core, data)
    }
    #[inline(always)]
    fn save_minecart(core: &EntityRef<'_>, m: &MinecartData) -> Compound {
        crate::mob::nbt::save_minecart(core, m)
    }
    #[inline(always)]
    fn save_mob(data: Option<&GameData>, core: &EntityRef<'_>, m: &MobData) -> Compound {
        crate::mob::nbt::save_mob(data, core, m)
    }
    #[inline(always)]
    fn save_orb(core: &EntityRef<'_>, o: &ExperienceOrbData) -> Compound {
        crate::mob::nbt::save_orb(core, o)
    }
    #[inline(always)]
    fn save_special(core: &EntityRef<'_>, data: &SpecialData) -> Option<Compound> {
        crate::mob::nbt::save_special(core, data)
    }
}

impl MobProjectile for Game {
    #[inline(always)]
    fn update_special_fluids(t: &mut crate::state::context::SpecialTick<'_, '_>) {
        crate::mob::boss::special::update_fluids(t);
    }
    #[inline(always)]
    fn arrow_of(ammo: &ItemStack) -> (EntityTypeId, ItemStack) {
        crate::mob::projectile::arrow_of(ammo)
    }
    #[inline(always)]
    fn bubble_columns(
        level: &Level,
        ents: &mut Entities,
        random: &mut LegacyRandom,
        cx: &mut MobContext,
        id: EntityId,
        from: Option<Vec3>,
        drag: BubbleDrag,
    ) {
        crate::mob::projectile::bubble_columns(level, ents, random, cx, id, from, drag);
    }
    #[inline(always)]
    fn can_be_hit_by_projectile(ents: &Entities, id: EntityId) -> bool {
        crate::mob::projectile::can_be_hit_by_projectile(ents, id)
    }
    #[inline(always)]
    fn can_hit_entity(
        ents: &Entities,
        target: EntityId,
        owner: Option<EntityId>,
        left_owner: bool,
    ) -> bool {
        crate::mob::projectile::can_hit_entity(ents, target, owner, left_owner)
    }
    #[inline(always)]
    fn is_arrow_kind(kind: EntityTypeId) -> bool {
        crate::mob::is_arrow_kind(kind)
    }
    #[inline(always)]
    fn outside_owner_range(ents: &Entities, owner: Option<EntityId>, probe: &Aabb) -> bool {
        crate::mob::projectile::outside_owner_range(ents, owner, probe)
    }
    #[inline(always)]
    fn shoot(
        random: &mut LegacyRandom,
        dir: Vec3,
        power: f32,
        uncertainty: f32,
    ) -> (Vec3, Rotation) {
        crate::mob::projectile::shoot(random, dir, power, uncertainty)
    }
    #[inline(always)]
    fn shoot_arrow(
        seeds: &Seeds,
        game_data: Option<&GameData>,
        ents: &mut Entities,
        level: Option<&Level>,
        network_ids: &NetworkIds,
        start: Vec3,
        dir: Vec3,
        launch: (f32, f32, Vec3),
        owner: Option<EntityId>,
        weapon: Option<(&ItemStack, f32)>,
        ammo: &ItemStack,
        crit: bool,
        pickup: u8,
    ) -> Option<EntityId> {
        crate::mob::projectile::shoot_arrow(
            seeds,
            game_data,
            ents,
            level,
            network_ids,
            start,
            dir,
            launch,
            owner,
            weapon,
            ammo,
            crit,
            pickup,
            None,
        )
        .projectile()
    }
}

impl MobShear for Game {
    #[inline(always)]
    fn shear_ready(data: Option<&GameData>, m: &MobData) -> bool {
        crate::mob::fam::shear::ready(data, m)
    }
    #[inline(always)]
    fn shear(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: SoundSource,
        tool: &ItemStack,
    ) {
        crate::mob::fam::shear::shear(level, ents, env, cx, id, source, tool);
    }
}

impl MobUndead for Game {
    #[inline(always)]
    fn dispense_ignite(level: &mut Level, pos: BlockPos) -> bool {
        crate::mob::fam::undead::cubes::dispense_ignite(level, pos)
    }
    #[inline(always)]
    fn dispense_swallow(level: &mut Level, pos: BlockPos, stack: &mut ItemStack) -> bool {
        crate::mob::fam::undead::cubes::dispense_swallow(level, pos, stack)
    }
    #[inline(always)]
    fn set_size(m: &mut MobData, size: i32, update_health: bool) {
        crate::mob::fam::undead::cubes::set_size(m, size, update_health);
    }
    #[inline(always)]
    fn size(m: &MobData) -> i32 {
        crate::mob::fam::undead::cubes::size(m)
    }
    #[inline(always)]
    fn swallowable(data: Option<&GameData>, s: &ItemStack) -> bool {
        crate::mob::fam::undead::cubes::swallowable(data, s)
    }
}

impl MobVillage for Game {
    #[inline(always)]
    fn is_villager_sleeping(m: &MobData) -> bool {
        crate::mob::fam::village::villager::is_villager_sleeping(m)
    }
    #[inline(always)]
    fn kick_out(m: &mut MobData) {
        crate::mob::fam::village::villager::kick_out(m);
    }
}

impl MobWildlife for Game {
    #[inline(always)]
    fn drop_off_nectar(m: &mut MobData) {
        crate::mob::fam::wildlife::bee::drop_off_nectar(m);
    }
    #[inline(always)]
    fn has_saved_flower_pos(m: &MobData) -> bool {
        crate::mob::fam::wildlife::bee::has_saved_flower_pos(m)
    }
    #[inline(always)]
    fn set_hive_pos(m: &mut MobData, pos: Option<BlockPos>) {
        crate::mob::fam::wildlife::bee::set_hive_pos(m, pos);
    }
    #[inline(always)]
    fn set_saved_flower_pos(m: &mut MobData, pos: BlockPos) {
        crate::mob::fam::wildlife::bee::set_saved_flower_pos(m, pos);
    }
    #[inline(always)]
    fn set_stay_out_of_hive(m: &mut MobData, ticks: i32) {
        crate::mob::fam::wildlife::bee::set_stay_out_of_hive(m, ticks);
    }
    #[inline(always)]
    fn thrown_kind(stack: &ItemStack) -> Option<MissileKind> {
        crate::mob::fam::wildlife::snowball::thrown_kind(stack)
    }
    #[inline(always)]
    fn wildlife_st_mut(m: &mut MobData) -> &mut crate::state::mob::fam::wildlife::State {
        crate::mob::fam::wildlife::st_mut(m)
    }
}

impl Spawn for Game {
    #[inline(always)]
    fn spawn_mob(
        entities: &mut Entities,
        network_ids: &NetworkIds,
        uuid: u128,
        pos: Vec3,
        rot: Rotation,
        mob: MobData,
    ) -> EntityId {
        crate::mob::spawn(entities, network_ids, uuid, pos, rot, mob)
    }
    #[inline(always)]
    fn add_mob(
        level: &mut Level,
        mob: MobData,
        pos: Vec3,
        y_rot: f32,
        reason: SpawnReason,
    ) -> EntityId {
        crate::mob::spawn::add_mob(level, mob, pos, y_rot, reason)
    }
    #[inline(always)]
    fn add_mob_looking(
        level: &mut Level,
        mob: MobData,
        pos: Vec3,
        rotation: (f32, (f32, f32)),
        extra: Vec<ExtraMob>,
        reason: SpawnReason,
    ) -> EntityId {
        crate::mob::spawn::add_mob_looking(level, mob, pos, rotation, extra, reason)
    }
    #[inline(always)]
    fn add_mob_with(
        level: &mut Level,
        mob: MobData,
        pos: Vec3,
        y_rot: f32,
        extra: Vec<ExtraMob>,
        reason: SpawnReason,
    ) -> EntityId {
        crate::mob::spawn::add_mob_with(level, mob, pos, y_rot, extra, reason)
    }
    #[inline(always)]
    fn add_extra_mobs(
        level: &mut Level,
        id: EntityId,
        pos: Vec3,
        y_rot: f32,
        extra: Vec<ExtraMob>,
        reason: SpawnReason,
    ) {
        crate::mob::spawn::add_extra(level, id, pos, y_rot, extra, reason.code());
    }
    #[inline(always)]
    fn mob_finalize(
        level: &Level,
        table: Option<&SpawnTable>,
        env: &Environment,
        mob: &mut MobData,
        pos: BlockPos,
        difficulty: Difficulty,
        group_index: u32,
        reason: SpawnReason,
        random: &mut LegacyRandom,
    ) -> Vec<ExtraMob> {
        crate::mob::spawn::finalize(
            level,
            table,
            env,
            mob,
            pos,
            difficulty,
            group_index,
            reason,
            random,
        )
    }
    #[inline(always)]
    fn with_level_random<R>(
        level: &mut Level,
        f: impl FnOnce(&Level, &mut LegacyRandom) -> R,
    ) -> R {
        crate::mob::spawn::with_level_random(level, f)
    }
    #[inline(always)]
    fn allowed_in_peaceful(path: &str) -> bool {
        crate::mob::spawn::allowed_in_peaceful(path)
    }
    #[inline(always)]
    fn check_spawn_obstruction(level: &Level, env: &Environment, mob: &MobData, pos: Vec3) -> bool {
        crate::mob::spawn::check_spawn_obstruction(level, env, mob, pos)
    }
    #[inline(always)]
    fn check_spawn_rules(
        level: &Level,
        env: &Environment,
        kind: Kind,
        pos: BlockPos,
        random: &mut LegacyRandom,
        reason: SpawnReason,
    ) -> bool {
        crate::mob::spawn::check_spawn_rules(level, env, kind, pos, random, reason)
    }
    #[inline(always)]
    fn in_block_tag(data: Option<&GameData>, state: BlockState, tag: BlockTag) -> bool {
        crate::mob::spawn::in_block_tag(data, state, tag)
    }
    #[inline(always)]
    fn is_valid_spawn(level: &Level, state: BlockState, type_id: EntityTypeId) -> bool {
        crate::mob::spawn::is_valid_spawn(level, state, type_id)
    }
}
