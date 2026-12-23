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

pub(crate) trait MobActions {
    fn damage_context<'a>(
        world: &'a EnchantWorld<'a>,
        data: Option<&GameData>,
        types: &'a DamageTypes,
        tags: &'a dyn EntityTags,
        victim: EntityId,
        source: &DamageSource,
    ) -> EnchantContext<'a>;
    fn baby_start_age(kind: Kind) -> i32;
    fn atan2_deg(y: f64, x: f64) -> f64;
    fn aim_deflect(
        ents: &mut Entities,
        target: EntityId,
        by: Option<EntityId>,
        owner: Option<EntityId>,
    ) -> bool;
    fn burning_ticks(ticks: i32, burning_time: f64) -> i32;
    fn player_attribute(
        ents: &Entities,
        player: EntityId,
        name: &str,
        base: f64,
        min: f64,
        max: f64,
    ) -> f64;
    fn player_data_attribute(p: &PlayerData, name: &str, base: f64, min: f64, max: f64) -> f64;
    fn is_angry(m: &MobData, game_time: i64) -> bool;
    fn target_anger_on_load(ents: &mut Entities, id: EntityId);
    fn constructor_y_rot(seed: i64) -> f32;
    fn entity_nbt_read_attributes(kind: EntityTypeId, tag: Option<&Tag>) -> Vec<NbtAttribute>;
    fn attribute(
        data: Option<&GameData>,
        m: &MobData,
        name: &str,
        base: f64,
        min: f64,
        max: f64,
    ) -> f64;
    fn eye_height(mob: &MobData) -> f64;
    fn valid_for_others(ents: &Entities, id: EntityId) -> bool;
    fn mob_has_target(ents: &Entities, difficulty: Difficulty, id: EntityId) -> bool;
    fn can_spawn_golem(level: &Level, top: BlockPos) -> bool;
    fn pumpkin_on_place(
        level: &mut Level,
        state: BlockState,
        pos: BlockPos,
        old: BlockState,
        moved_by_piston: bool,
    );
    fn entity_component(ents: &Entities, id: EntityId, cid: u16) -> Option<Box<[u8]>>;
    fn class_components(ents: &Entities, id: EntityId) -> Vec<(&'static str, Tag)>;
    fn block_shape_changed(level: &mut Level, pos: BlockPos);
    fn shear_off_all_leash_connections(
        ents: &mut Entities,
        env: &mut Env<'_>,
        id: EntityId,
        player: Option<EntityId>,
    ) -> bool;
    fn mob_view_vector(x_rot: f32, y_rot: f32) -> Vec3;
}

pub(crate) trait MobAnimal {
    fn can_use_slot(m: &MobData, slot: EquipmentSlot) -> bool;
    fn spawn_egg_type(stack: &ItemStack) -> Option<EntityTypeId>;
    fn spawn_entity_from_item(
        level: &mut Level,
        ty: EntityTypeId,
        stack: &ItemStack,
        pos: BlockPos,
        reason: SpawnReason,
        try_move_down: bool,
        op: bool,
    ) -> Option<EntityId>;
    fn spawn_from_item(
        level: &mut Level,
        kind: Kind,
        stack: &ItemStack,
        pos: BlockPos,
        reason: SpawnReason,
        try_move_down: bool,
        moved_up: bool,
    ) -> Option<EntityId>;
}

pub(crate) trait MobBoss {
    fn apply_darkness_around(
        data: Option<&GameData>,
        ents: &mut Entities,
        env: Option<&Env<'_>>,
        position: Vec3,
        source: Option<EntityId>,
        radius: f64,
    );
    fn warden_handle_game_event(
        level: &mut Level,
        id: EntityId,
        event: u16,
        context: GameEventContext,
        source: Vec3,
    );
    fn is_digging_or_emerging(ents: &Entities, id: EntityId) -> bool;
    fn listener_eye_height(level: &Level, id: EntityId) -> Option<f64>;
    fn try_spawn_triggered(
        level: &mut Level,
        start: BlockPos,
        attempts: i32,
        range_xz: i32,
        range_y: i32,
    ) -> bool;
    fn can_spawn_mob(level: &Level, pos: BlockPos, difficulty: Difficulty) -> bool;
    fn check_spawn(
        level: &mut Level,
        pos: BlockPos,
        difficulty: Difficulty,
        seed: i64,
    ) -> Option<EntityId>;
    fn skull_block_resistance(dangerous: bool, state: BlockState, resistance: f32) -> f32;
}

pub(crate) trait MobBrainy {
    fn dispense_brush(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        brush: &ItemStack,
    ) -> bool;
}

pub(crate) trait MobCombat {
    fn combat_hurt(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        target: EntityId,
        source: DamageSource,
        amount: f32,
    ) -> bool;
    fn knockback(
        velocity: Vec3,
        on_ground: bool,
        power: f64,
        xd: f64,
        zd: f64,
        resistance: f64,
        random: &mut LegacyRandom,
    ) -> Option<Vec3>;
    fn attacker_name(ents: &Entities, env: &Env<'_>, id: EntityId) -> Option<AttackerName>;
    fn attackers(
        data: Option<&GameData>,
        ents: &Entities,
        target: EntityId,
        source: &DamageSource,
    ) -> Option<Box<Attackers>>;
    fn custom_named_item(stack: &ItemStack) -> Option<Component>;
}

pub(crate) trait MobCompanion {
    fn dispense_chest(ents: &mut Entities, id: EntityId) -> Option<&'static str>;
    fn parrot_ambient(difficulty: Difficulty, random: &mut impl RandomSource) -> &'static str;
    fn imitation(
        ents: &Entities,
        area: &Aabb,
        random: &mut impl RandomSource,
        ids: &mut Vec<EntityId>,
    ) -> Option<(&'static str, f32)>;
}

pub(crate) trait MobFamily {
    fn mob_sound_volume(m: &MobData) -> f32;
}

pub(crate) trait MobIllager {
    fn is_ominous_banner(data: Option<&GameData>, stack: &ItemStack) -> bool;
    fn illager_st(m: &MobData) -> &crate::state::mob::fam::illager::State;
}

pub(crate) trait MobKinds {
    fn ambient_sound(data: Option<&GameData>, m: &mut MobData) -> Option<&'static str>;
    fn death_sound(data: Option<&GameData>, m: &MobData) -> &'static str;
    fn mob_dimensions(m: &MobData) -> Dimensions;
    fn walk_target_value(kind: Kind, level: &Level, env: &Environment, pos: BlockPos) -> f64;
}

pub(crate) trait MobLiving {
    fn freeze_for_ticks(t: &mut Tick<'_, '_>, ticks: i32);
    fn apply_fluid_impulse(old: Vec3, impulse: Vec3) -> Vec3;
    fn fluid_currents(
        level: &Level,
        facts: &BlockFacts,
        aabb: Aabb,
        eye: Vec3,
    ) -> (FluidContact, Currents);
    fn fluid_flow(
        level: &dyn Blocks,
        facts: &BlockFacts,
        pos: BlockPos,
        fluid: FluidState,
        water: bool,
    ) -> Vec3;
    fn regain(t: &mut Tick<'_, '_>, id: EntityId, amount: f32, reason: u32) -> Option<f32>;
    fn move_by_piston(t: &mut Tick<'_, '_>, delta: Vec3);
    fn move_self(t: &mut Tick<'_, '_>, delta: Vec3);
    fn render_invisible(state: BlockState) -> bool;
    fn lava_motion(v: Vec3, gravity: f64, falling: bool, shallow: bool, sprinting: bool) -> Vec3;
}

pub(crate) trait MobMissile {
    fn hit_block(
        level: &Level,
        cx: &mut MobContext,
        projectile: EntityId,
        block: BlockPos,
        at: Vec3,
    );
    fn hit_event(
        level: &Level,
        ents: &Entities,
        projectile: EntityId,
        shooter: Option<EntityId>,
        hit: HitWhat,
    ) -> bool;
    fn land_event(
        out: &mut Vec<Effect>,
        level: &Level,
        projectile: EntityId,
        owner: Option<EntityId>,
        block: Option<BlockPos>,
        at: Vec3,
    );
    fn missile_load(
        seeds: &Seeds,
        data: Option<&GameData>,
        tag: &Compound,
    ) -> Option<(LoadedEntity, MissileData)>;
    fn resolve_owner(
        ents: &Entities,
        owner: Option<EntityId>,
        uuid: Option<u128>,
    ) -> Option<EntityId>;
    fn missile_save(core: &EntityRef<'_>, d: &MissileData, owner: Option<u128>) -> Compound;
    fn shoot_event(out: &mut Vec<Effect>, pos: Vec3, owner: Option<EntityId>);
    fn missile_spawn(
        ents: &mut Entities,
        network_ids: &NetworkIds,
        uuid: u128,
        pos: Vec3,
        velocity: Vec3,
        rot: Rotation,
        data: MissileData,
    ) -> EntityId;
}

pub(crate) trait MobMount {
    fn allay_handle_game_event(
        level: &mut Level,
        id: EntityId,
        kind: EntityListener,
        event: u16,
        context: GameEventContext,
        source: Vec3,
    );
    fn golem(m: &MobData) -> CopperGolem;
    fn creaking_mut(m: &mut MobData) -> &mut Creaking;
    fn set_transient(m: &mut MobData, pos: BlockPos);
    fn new_ghastling(seed: i64) -> MobData;
    fn on_still_timeout(m: &MobData) -> bool;
    fn new_charge(kind: MissileKind) -> MissileData;
}

pub(crate) trait MobNbt {
    fn load_arrow(
        seeds: &Seeds,
        tag: &Compound,
        seed: Option<i64>,
    ) -> Option<(LoadedEntity, ArrowData)>;
    fn load_boat(tag: &Compound, seed: i64) -> Option<(LoadedEntity, BoatData)>;
    fn load_cloud(tag: &Compound) -> Option<(Vec3, u128, CloudData)>;
    fn load_minecart(tag: &Compound, seed: i64) -> Option<(LoadedEntity, MinecartData)>;
    fn load_mob(tag: &Compound, seed: i64) -> Option<LoadedMob>;
    fn load_orb(seeds: &Seeds, tag: &Compound) -> Option<(Vec3, Vec3, u128, ExperienceOrbData)>;
    fn load_special(
        tag: &Compound,
        seed: i64,
    ) -> Option<(EntityTypeId, Vec3, Vec3, Rotation, u128, SpecialData)>;
    fn save_arrow(core: &EntityRef<'_>, a: &ArrowData, owner: Option<u128>) -> Compound;
    fn save_boat(core: &EntityRef<'_>, b: &BoatData, leash: Option<LeashRef>) -> Compound;
    fn save_cloud(core: &EntityRef<'_>, data: &CloudData) -> Compound;
    fn save_minecart(core: &EntityRef<'_>, m: &MinecartData) -> Compound;
    fn save_mob(data: Option<&GameData>, core: &EntityRef<'_>, m: &MobData) -> Compound;
    fn save_orb(core: &EntityRef<'_>, o: &ExperienceOrbData) -> Compound;
    fn save_special(core: &EntityRef<'_>, data: &SpecialData) -> Option<Compound>;
}

pub(crate) trait MobProjectile {
    fn update_special_fluids(t: &mut crate::state::context::SpecialTick<'_, '_>);
    fn arrow_of(ammo: &ItemStack) -> (EntityTypeId, ItemStack);
    fn bubble_columns(
        level: &Level,
        ents: &mut Entities,
        random: &mut LegacyRandom,
        cx: &mut MobContext,
        id: EntityId,
        from: Option<Vec3>,
        drag: BubbleDrag,
    );
    fn can_be_hit_by_projectile(ents: &Entities, id: EntityId) -> bool;
    fn can_hit_entity(
        ents: &Entities,
        target: EntityId,
        owner: Option<EntityId>,
        left_owner: bool,
    ) -> bool;
    fn is_arrow_kind(kind: EntityTypeId) -> bool;
    fn outside_owner_range(ents: &Entities, owner: Option<EntityId>, probe: &Aabb) -> bool;
    fn shoot(
        random: &mut LegacyRandom,
        dir: Vec3,
        power: f32,
        uncertainty: f32,
    ) -> (Vec3, Rotation);
    #[allow(
        clippy::too_many_arguments,
        reason = "mirror the split borrows of world state in the gameplay function"
    )]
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
    ) -> Option<EntityId>;
}

pub(crate) trait MobShear {
    fn shear_ready(data: Option<&GameData>, m: &MobData) -> bool;
    fn shear(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: SoundSource,
        tool: &ItemStack,
    );
}

pub(crate) trait MobUndead {
    fn dispense_ignite(level: &mut Level, pos: BlockPos) -> bool;
    fn dispense_swallow(level: &mut Level, pos: BlockPos, stack: &mut ItemStack) -> bool;
    fn set_size(m: &mut MobData, size: i32, update_health: bool);
    fn size(m: &MobData) -> i32;
    fn swallowable(data: Option<&GameData>, s: &ItemStack) -> bool;
}

pub(crate) trait MobVillage {
    fn is_villager_sleeping(m: &MobData) -> bool;
    fn kick_out(m: &mut MobData);
}

pub(crate) trait MobWildlife {
    fn drop_off_nectar(m: &mut MobData);
    fn has_saved_flower_pos(m: &MobData) -> bool;
    fn set_hive_pos(m: &mut MobData, pos: Option<BlockPos>);
    fn set_saved_flower_pos(m: &mut MobData, pos: BlockPos);
    fn set_stay_out_of_hive(m: &mut MobData, ticks: i32);
    fn thrown_kind(stack: &ItemStack) -> Option<MissileKind>;
    fn wildlife_st_mut(m: &mut MobData) -> &mut crate::state::mob::fam::wildlife::State;
}

pub(crate) trait Spawn {
    fn spawn_mob(
        entities: &mut Entities,
        network_ids: &NetworkIds,
        uuid: u128,
        pos: Vec3,
        rot: Rotation,
        mob: MobData,
    ) -> EntityId;
    fn add_mob(
        level: &mut Level,
        mob: MobData,
        pos: Vec3,
        y_rot: f32,
        reason: SpawnReason,
    ) -> EntityId;
    fn add_mob_looking(
        level: &mut Level,
        mob: MobData,
        pos: Vec3,
        rotation: (f32, (f32, f32)),
        extra: Vec<ExtraMob>,
        reason: SpawnReason,
    ) -> EntityId;
    fn add_mob_with(
        level: &mut Level,
        mob: MobData,
        pos: Vec3,
        y_rot: f32,
        extra: Vec<ExtraMob>,
        reason: SpawnReason,
    ) -> EntityId;
    fn add_extra_mobs(
        level: &mut Level,
        id: EntityId,
        pos: Vec3,
        y_rot: f32,
        extra: Vec<ExtraMob>,
        reason: SpawnReason,
    );
    #[allow(
        clippy::too_many_arguments,
        reason = "mirror the split borrows of world state in the gameplay function"
    )]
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
    ) -> Vec<ExtraMob>;
    fn with_level_random<R>(level: &mut Level, f: impl FnOnce(&Level, &mut LegacyRandom) -> R)
    -> R;
    fn allowed_in_peaceful(path: &str) -> bool;
    fn check_spawn_obstruction(level: &Level, env: &Environment, mob: &MobData, pos: Vec3) -> bool;
    fn check_spawn_rules(
        level: &Level,
        env: &Environment,
        kind: Kind,
        pos: BlockPos,
        random: &mut LegacyRandom,
        reason: SpawnReason,
    ) -> bool;
    fn in_block_tag(data: Option<&GameData>, state: BlockState, tag: BlockTag) -> bool;
    fn is_valid_spawn(level: &Level, state: BlockState, type_id: EntityTypeId) -> bool;
}
