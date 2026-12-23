//! The villager family hooks: lifecycle, ticking, hurt, interaction and NBT.

use super::super::gossip::Gossips;
use super::super::{merchant, state, state_mut};
use super::{
    FamilyHooks, Hooks, Hurt, Interact, MALUS, NoGoal, ReputationEvent, SpawnContext, SpawnReason,
    entity_event, is_sleeping, is_villager_bed, lobotomized, maybe_decay_gossip, pick_up, plains,
    profession, rebuild_brain, refresh_brain, release_all_pois, reputation_event, set_profession,
    stop_sleeping, type_id, vs, vs_mut, wants_to_pick_up, work_while_trapped,
};
use crate::entity_data::DataWriter;
use crate::entity_data::serializer;
use crate::item::ItemStack;
use crate::mob::animal::Interaction;
use crate::mob::brain;
use crate::mob::path::MalusTable;
use crate::mob::{Kind, MobData, Tick};
use crate::state::damage::DamageSource;
use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};
use hybrid_world::entity::Dimensions;

impl FamilyHooks for Hooks {
    type Goal = NoGoal;

    fn is_monster(_kind: Kind) -> bool {
        false
    }
    fn ageable(_kind: Kind) -> bool {
        true
    }
    fn ambient_sound_interval(_kind: Kind) -> i32 {
        80
    }
    fn remove_when_far_away(_kind: Kind) -> bool {
        false
    }
    fn remove_when_far_away_mob(_m: &MobData, _dist_sqr: f64) -> bool {
        false
    }
    fn malus(_kind: Kind) -> &'static MalusTable {
        MALUS
    }
    fn ambient_sound(
        _data: Option<&hybrid_gamedata::GameData>,
        m: &mut MobData,
    ) -> Option<&'static str> {
        if is_sleeping(m) {
            None
        } else if state(m).merchant.trading_player.is_some() {
            Some(names::sound_event::ENTITY_VILLAGER_TRADE)
        } else {
            Some(names::sound_event::ENTITY_VILLAGER_AMBIENT)
        }
    }
    fn experience_reward(_m: &mut MobData) -> i32 {
        0
    }
    fn dimensions(m: &MobData) -> Option<Dimensions> {
        if is_sleeping(m) {
            return Some(Dimensions {
                width: 0.2,
                height: 0.2,
            });
        }
        m.baby.then_some(Dimensions {
            width: 0.49,
            height: 0.98,
        })
    }

    fn init(m: &mut MobData) {
        state_mut(m);
        m.nav.can_open_doors = true;
        m.nav.can_float = true;
        let follow = m.attrs.follow_range;
        m.nav.set_required_path_length(48.0, follow);
        m.can_pick_up_loot = true;
        rebuild_brain(m, None);
    }

    /// `registerBrainGoals`: the brain made in the constructor (or from the saved one) takes
    /// the scheduled activity at once.
    fn created(m: &mut MobData, game_time: i64, day_time: i64) {
        if let Some(b) = m.brain.as_deref_mut() {
            b.update_activity_from_schedule(game_time, day_time);
        }
    }

    fn finalize_spawn(
        _data: Option<&hybrid_gamedata::GameData>,
        m: &mut MobData,
        ctx: &mut SpawnContext<'_>,
        _random: &mut crate::mob::fam::SpawnRandom,
    ) {
        if ctx.reason == SpawnReason::Breeding {
            set_profession(m, profession::NONE);
        }
        // `finalizeVillagerType`.
        if !vs(m).data_finalized {
            let biome = ctx
                .biome
                .map_or(names::worldgen::biome::PLAINS, |b| &*b.name);
            let ty = crate::mob::fam::undead::zombies::villager_type_of_biome(biome);
            let v = vs_mut(m);
            v.villager_type = type_id(ty);
            v.data_finalized = true;
        }
    }

    fn walk_target_value(
        _kind: Kind,
        _level: &crate::state::Level,
        _env: &crate::mob::Environment,
        _pos: BlockPos,
    ) -> f64 {
        // `PathfinderMob.getWalkTargetValue`: villagers are no animals.
        0.0
    }

    fn before_tick(t: &mut Tick<'_, '_>) {
        // `LivingEntity.tick`: out of a bed that is gone.
        if let Some(bed) = vs(t.mob_ref()).sleeping_pos {
            let kicked = std::mem::take(&mut vs_mut(t.mob()).kicked_out);
            let state = t.level.block(bed);
            if kicked
                || !is_villager_bed(t.level.game_data(), state)
                || crate::block::bed::sleep_height(t.level, state, bed).is_none()
            {
                stop_sleeping(t);
            }
        }
    }

    fn hurt_filter(h: &mut Hurt<'_, '_>, amount: f32) -> Option<f32> {
        // `hurtServer`: a hit wakes a sleeper.
        if h.ents.mob(h.target).is_some_and(is_sleeping) {
            let mut t = crate::mob::fam::brainy::hurt_tick(h);
            stop_sleeping(&mut t);
        }
        Some(amount)
    }

    fn after_tick(t: &mut Tick<'_, '_>) {
        // The end of `LivingEntity.tick`: sleepers look straight, also one that fell asleep
        // in this tick's `aiStep`.
        if is_sleeping(t.mob_ref()) {
            let mut e = t.core_mut();
            let mut rot = e.as_ref().rot();
            rot.x_rot = 0.0;
            e.set_rot(rot);
        }
        // `Villager.tick` after `super.tick()`.
        let s = state_mut(t.mob());
        if s.merchant.unhappy_counter > 0 {
            s.merchant.unhappy_counter -= 1;
            t.core_mut().mark_data_dirty();
        }
        maybe_decay_gossip(t);
    }

    fn ai_step(t: &mut Tick<'_, '_>) {
        // `ageBoundaryReached` → `refreshBrain`.
        if t.mob_ref().baby != vs(t.mob_ref()).brain_baby {
            refresh_brain(t);
        }
    }

    fn custom_server_ai_step(t: &mut Tick<'_, '_>) {
        if lobotomized(t) {
            work_while_trapped(t);
        } else {
            brain::tick(t);
        }
        if !t.exists() || t.mob_ref().removed {
            return;
        }
        if let Some(player) = state_mut(t.mob()).merchant.last_traded_player.take() {
            let me = t.id;
            reputation_event(t.ents, ReputationEvent::Trade, player, me);
            entity_event(t, me, 14);
        }
        if !t.mob_ref().no_ai && t.mob().random.next_int_bounded(100) == 0 {
            let pos = t.block_pos();
            if t.ents
                .raids
                .raid_at(pos)
                .is_some_and(|r| r.is_active() && !r.is_over())
            {
                let me = t.id;
                entity_event(t, me, 42);
            }
        }
        let s = &state(t.mob_ref()).merchant;
        if s.offers.as_ref().is_none_or(|o| o.0.is_empty()) && s.trading_player.is_some() {
            merchant::stop_trading(t);
        }
    }

    fn thunder_hit(h: &mut Hurt<'_, '_>) -> bool {
        let mut t = crate::mob::fam::brainy::hurt_tick(h);
        super::super::conversions::struck_by_lightning(&mut t)
    }

    fn after_hurt(h: &mut Hurt<'_, '_>, _amount: f32) {
        // `setLastHurtByMob`: the gossip about the attacker, angry particles for players.
        let Some(cause) = h.source.cause else {
            return;
        };
        let living = h.ents.mob(cause).is_some() || h.ents.player(cause).is_some();
        if !living {
            return;
        }
        let target = h.target;
        reputation_event(h.ents, ReputationEvent::VillagerHurt, cause, target);
        let alive = h.ents.mob(target).is_some_and(MobData::is_alive);
        if alive && h.ents.player(cause).is_some() {
            crate::mob::animal::entity_event(h.ents, h.env, target, 13);
        }
    }

    fn on_dying(h: &mut Hurt<'_, '_>) {
        let source: DamageSource = h.source;
        let mut t = crate::mob::fam::brainy::hurt_tick(h);
        // `tellWitnessesThatIWasMurdered`.
        if let Some(murderer) = source.cause {
            let mut witnesses = Vec::new();
            crate::mob::brain::sensing::visible_find_all(
                &mut t,
                |t, id| t.ents.mob(id).is_some_and(|m| m.kind == Kind::Villager),
                &mut witnesses,
            );
            for w in witnesses {
                reputation_event(t.ents, ReputationEvent::VillagerKilled, murderer, w);
            }
        }
        release_all_pois(&mut t);
    }

    fn on_die(h: &mut Hurt<'_, '_>) {
        let source: DamageSource = h.source;
        let mut t = crate::mob::fam::brainy::hurt_tick(h);
        stop_sleeping(&mut t);
        merchant::stop_trading(&mut t);
        if let Some(killer) = source.cause {
            super::super::conversions::killed_by_zombie(&mut t, killer);
        }
    }

    fn interact(ix: &mut Interact<'_, '_>) -> Interaction {
        merchant::interact(ix)
    }

    fn encode_data(w: &mut DataWriter<'_>, m: &MobData) {
        let s = state(m);
        let v = &s.villager;
        w.boolean(16, m.baby, false);
        w.boolean(17, m.age_locked, false);
        w.int(18, s.merchant.unhappy_counter, 0);
        let default =
            v.villager_type == plains() && v.profession == profession::NONE && v.level == 1;
        w.raw(19, serializer::VILLAGER_DATA, default, |o| {
            hybrid_protocol::codec::write_varint(o, i32::from(v.villager_type));
            hybrid_protocol::codec::write_varint(o, i32::from(v.profession));
            hybrid_protocol::codec::write_varint(o, v.level);
        });
        w.boolean(20, v.data_finalized, false);
        w.optional_block_pos(14, v.sleeping_pos);
    }

    fn pick_up_items(t: &mut Tick<'_, '_>) {
        let rules = crate::mob::equipment::PickupRules {
            wants: wants_to_pick_up,
            preferred_weapon: None,
        };
        crate::mob::equipment::pick_up_items(t, &rules, Some(pick_up), (1.0, 0.0, 1.0));
    }

    fn wants_to_pick_up(t: &Tick<'_, '_>, stack: &ItemStack) -> bool {
        wants_to_pick_up(t.level.game_data(), t.mob_ref(), stack)
    }

    fn save(_data: Option<&hybrid_gamedata::GameData>, m: &MobData, out: &mut Compound) {
        out.insert("Age", m.age);
        out.insert("ForcedAge", m.forced_age);
        out.insert("AgeLocked", m.age_locked);
        merchant::save(&state(m).merchant, out);
        let v = vs(m);
        let name = |r: &hybrid_data::registry::Registry, id: u16| {
            r.name(id)
                .unwrap_or(names::villager_profession::NONE)
                .to_owned()
        };
        out.insert(
            "VillagerData",
            Compound::new()
                .with(
                    "type",
                    name(&hybrid_data::registry::VILLAGER_TYPE, v.villager_type),
                )
                .with(
                    "profession",
                    name(&hybrid_data::registry::VILLAGER_PROFESSION, v.profession),
                )
                .with("level", v.level),
        );
        out.insert("VillagerDataFinalized", v.data_finalized);
        out.insert("FoodLevel", Tag::Byte(v.food_level as i8));
        out.insert("Gossips", v.gossips.save());
        let merchant = &state(m).merchant;
        out.insert("Xp", merchant.villager_xp);
        out.insert("LastRestock", merchant.last_restock);
        out.insert("LastGossipDecay", v.last_gossip_decay);
        out.insert("RestocksToday", merchant.restocks_today);
        if let Some(p) = v.sleeping_pos {
            out.insert("sleeping_pos", Tag::IntArray(vec![p.x, p.y, p.z]));
        }
        if let Some(b) = m.brain.as_deref() {
            brain::save(b, out);
        }
    }

    fn load(m: &mut MobData, tag: &Compound) {
        let int = |k: &str| crate::mob::entity_nbt::get_int(tag, k);
        let long = |k: &str| tag.get(k).and_then(crate::mob::entity_nbt::long_value);
        if let Some(age) = int("Age") {
            m.age = age;
            m.baby = age < 0;
        }
        m.age_locked = tag.get_bool_or("AgeLocked", false);
        if let Some(f) = int("ForcedAge") {
            m.forced_age = f;
        }
        merchant::load(&mut state_mut(m).merchant, tag);
        let finalized = tag.get_bool_or("VillagerDataFinalized", false);
        let data = tag.get("VillagerData").and_then(Tag::as_compound);
        if finalized || data.is_some() {
            let mut ty = plains();
            let mut prof = profession::NONE;
            let mut level = 1;
            if let Some(d) = data {
                if let Some(t) = d
                    .get("type")
                    .and_then(Tag::as_str)
                    .and_then(|n| hybrid_data::registry::VILLAGER_TYPE.id(n))
                {
                    ty = t;
                }
                if let Some(p) = d
                    .get("profession")
                    .and_then(Tag::as_str)
                    .and_then(|n| hybrid_data::registry::VILLAGER_PROFESSION.id(n))
                {
                    prof = p;
                }
                if let Some(l) = crate::mob::entity_nbt::get_int(d, "level") {
                    level = l.max(1);
                }
            }
            let v = vs_mut(m);
            v.data_finalized = true;
            v.villager_type = ty;
            v.profession = prof;
            v.level = level;
        }
        let v = vs_mut(m);
        v.food_level = int("FoodLevel").unwrap_or(0);
        v.gossips = Gossips::load(tag.get("Gossips"));
        v.last_gossip_decay = long("LastGossipDecay").unwrap_or(0);
        if let Some(Tag::IntArray(p)) = tag.get("sleeping_pos")
            && p.len() == 3
        {
            v.sleeping_pos = Some(BlockPos::new(p[0], p[1], p[2]));
        }
        let merchant = &mut state_mut(m).merchant;
        merchant.villager_xp = int("Xp").unwrap_or(0);
        merchant.last_restock = long("LastRestock").unwrap_or(0);
        merchant.restocks_today = int("RestocksToday").unwrap_or(0);
        rebuild_brain(m, None);
        if let Some(b) = m.brain.as_deref_mut() {
            brain::load(b, tag);
        }
    }
}
