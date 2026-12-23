//! Start and tick of the villager behaviours: farming, trading, gifts and breeding.

use crate::actions::{FireworkActions, Game};
use hybrid_data::names;

use super::super::villager::{self as v, profession, vs, vs_mut};
use super::super::{state, state_mut};
use super::{
    Behavior, SPEED, close_doors, closer_than_block, closer_to_center, crop_at_max, crop_growing,
    global_pos, here, is_farmland, is_jumpable, nearest_hero, no_blocks_above, on_or_over_bed,
    pick_crop, pick_farmland, play_block_sound, prof, seed_block,
};
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::brain::behavior::{self as bh};
use crate::mob::brain::{
    Activity, MemValue, MemoryType as M, Tracker, WalkTarget, brain, brain_ref,
};
use crate::mob::{Tick, WorldAction};
use crate::poi::{Occupancy, PoiType};
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::block::property::LEVEL;
use hybrid_data::item::ids as items;
use hybrid_world::entity::EntityId;

pub fn behavior_start(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::PanicTrigger => {
            if brain_ref(t).has(M::HurtBy) || brain_ref(t).has(M::NearestHostile) {
                let br = brain(t);
                if !br.is_active(Activity::Panic) {
                    for m in [
                        M::Path,
                        M::WalkTarget,
                        M::LookTarget,
                        M::BreedTarget,
                        M::InteractionTarget,
                    ] {
                        br.erase(m);
                    }
                }
                br.set_active_activity_if_possible(Activity::Panic);
            }
        }
        Behavior::FollowTradingPlayer => follow_player(t),
        Behavior::WorkAtPoi { composter, .. } => {
            let job = global_pos(t, M::JobSite);
            let br = brain(t);
            br.set(M::LastWorkedAtPoi, MemValue::Long(now));
            if let Some(g) = &job {
                br.set(M::LookTarget, MemValue::Look(Tracker::block(g.pos)));
            }
            v::play_work_sound(t);
            if *composter && let Some(g) = job {
                use_composter(t, g.pos);
            }
            if super::super::merchant::should_restock(t) {
                super::super::merchant::restock(t);
            }
        }
        Behavior::HarvestFarmland {
            target, next_ok, ..
        } => {
            if now > *next_ok
                && let Some(p) = *target
            {
                let br = brain(t);
                br.set(M::LookTarget, MemValue::Look(Tracker::block(p)));
                br.set(M::WalkTarget, MemValue::Walk(WalkTarget::block(p, 0.5, 1)));
            }
        }
        Behavior::UseBonemeal {
            crop,
            next_cycle,
            worked,
            ..
        } => {
            target_crop(t, *crop);
            let meal = ItemStack::new(items::BONE_MEAL.0, 1);
            let changed =
                !crate::item::matches(t.mob_ref().equipment.get(EquipmentSlot::MainHand), &meal);
            crate::equip::tick_set_item_slot(t, EquipmentSlot::MainHand, meal);
            t.core_mut().mark_data_dirty();
            if changed {
                crate::mob::equipment::broadcast(t);
            }
            *next_cycle = now;
            *worked = 0;
        }
        Behavior::ShowTrades {
            cycle,
            index,
            look_time,
        } => {
            look_at_interaction_target(t);
            *cycle = 0;
            *index = 0;
            *look_time = 40;
        }
        Behavior::GiveGift { given, since, .. } => {
            *given = false;
            *since = now;
            if let Some(hero) = nearest_hero(t) {
                let br = brain(t);
                br.set(M::InteractionTarget, MemValue::Entity(hero));
                br.set(M::LookTarget, MemValue::Look(Tracker::entity(hero, true)));
            }
        }
        Behavior::JumpOnBed {
            bed,
            time_to_reach,
            jumps,
            cooldown,
        } => {
            if let Some(p) = brain_ref(t).pos(M::NearestBed) {
                *bed = Some(p);
                *time_to_reach = 100;
                *jumps = 3 + t.env.random.next_int_bounded(4);
                *cooldown = 0;
                brain(t).set(
                    M::WalkTarget,
                    MemValue::Walk(WalkTarget::block(p, SPEED, 0)),
                );
            }
        }
        Behavior::SleepInBed { next_ok } => {
            if now > *next_ok {
                if brain_ref(t).has(M::DoorsToClose) {
                    close_doors(t, None, None);
                }
                if let Some(home) = global_pos(t, M::Home)
                    && v::start_sleeping(t, home.pos)
                {
                    brain(t).set(M::LastSlept, MemValue::Long(now));
                }
                let br = brain(t);
                br.erase(M::WalkTarget);
                br.erase(M::CantReachWalkTargetSince);
            }
        }
        Behavior::TradeWithVillager => {
            let Some(target) = brain_ref(t).entity(M::InteractionTarget) else {
                return;
            };
            bh::lock_gaze_and_walk_to_each_other(t, target, 0.5, 2);
            let theirs = t
                .ents
                .mob(target)
                .map_or(profession::NONE, |m| vs(m).profession);
            let mine = v::requested_items(prof(t));
            let trades = v::requested_items(theirs)
                .iter()
                .copied()
                .filter(|i| !mine.contains(i))
                .collect();
            vs_mut(t.mob()).willing_trades = trades;
        }
        Behavior::MakeLove { birth } => {
            let Some(target) = brain_ref(t).entity(M::BreedTarget) else {
                return;
            };
            bh::lock_gaze_and_walk_to_each_other(t, target, 0.5, 2);
            v::entity_event(t, target, 18);
            let me = t.id;
            v::entity_event(t, me, 18);
            let d = 275 + t.mob().random.next_int_bounded(50);
            *birth = now + i64::from(d);
        }
        _ => {}
    }
}

fn follow_player(t: &mut Tick<'_, '_>) {
    let Some(p) = state(t.mob_ref()).merchant.trading_player else {
        return;
    };
    let br = brain(t);
    br.set(
        M::WalkTarget,
        MemValue::Walk(WalkTarget::entity(p, SPEED, 2)),
    );
    br.set(M::LookTarget, MemValue::Look(Tracker::entity(p, true)));
}

fn target_crop(t: &mut Tick<'_, '_>, crop: Option<BlockPos>) {
    if let Some(p) = crop {
        let br = brain(t);
        br.set(M::LookTarget, MemValue::Look(Tracker::block(p)));
        br.set(M::WalkTarget, MemValue::Walk(WalkTarget::block(p, 0.5, 1)));
    }
}

fn look_at_interaction_target(t: &mut Tick<'_, '_>) -> Option<EntityId> {
    let target = brain_ref(t).entity(M::InteractionTarget)?;
    brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(target, true)));
    Some(target)
}

/// The villager's main hand item; the players tracking it see a change
/// (`detectEquipmentUpdates`).
pub(super) fn set_held(t: &mut Tick<'_, '_>, stack: ItemStack, drop_chance: f32) {
    let held = t.mob_ref().equipment.get(EquipmentSlot::MainHand);
    let changed = !crate::item::matches(held, &stack);
    crate::equip::tick_set_item_slot(t, EquipmentSlot::MainHand, stack);
    t.mob().equipment.drop_chances[usize::from(EquipmentSlot::MainHand.ordinal())] = drop_chance;
    t.core_mut().mark_data_dirty();
    if changed {
        crate::mob::equipment::broadcast(t);
    }
}

/// `WorkAtComposter.useWorkstation`: bread from wheat, then seeds into the composter.
fn use_composter(t: &mut Tick<'_, '_>, pos: BlockPos) {
    const COMPOSTABLE: [u16; 2] = [items::WHEAT_SEEDS.0, items::BEETROOT_SEEDS.0];
    let mut state = t.level.block(pos);
    if state.block().name() != names::block::COMPOSTER {
        return;
    }
    // `makeBread`.
    {
        let inv = &mut state_mut(t.mob()).merchant.inventory;
        if v::count_item(inv, items::BREAD.0) <= 36 {
            let wheat = v::count_item(inv, items::WHEAT.0);
            let bread = (wheat / 3).min(3);
            if bread != 0 {
                v::remove_item_type(inv, items::WHEAT.0, bread * 3);
                let rest = v::add_item(inv, &ItemStack::new(items::BREAD.0, bread));
                if !rest.is_empty() {
                    let at = t.pos() + Vec3::new(0.0, 0.5, 0.0);
                    let dropper = Some((t.core().uuid(), t.core().kind()));
                    crate::mob::fam::undead::drop_item(t.env, at, rest, dropper);
                }
            }
        }
    }
    let events = crate::game_events::events();
    let center = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    );
    if state.get(LEVEL).unwrap_or(0) == 8 && t.may_change_block(pos, state.set(LEVEL, 0)) {
        // `ComposterBlock.extractProduce(body, ...)`:
        // `atLowerCornerWithOffset(pos, 0.5, 1.01, 0.5).offsetRandomXZ(random, 0.7F)`.
        let r = &mut *t.env.random;
        let ox = f64::from((r.next_float() - 0.5) * 0.7);
        let oz = f64::from((r.next_float() - 0.5) * 0.7);
        let at = Vec3::new(
            f64::from(pos.x) + 0.5 + ox,
            f64::from(pos.y) + 1.01,
            f64::from(pos.z) + 0.5 + oz,
        );
        let dropper = Some((t.core().uuid(), t.core().kind()));
        let bone_meal = ItemStack::new(items::BONE_MEAL.0, 1);
        crate::mob::fam::undead::drop_item(t.env, at, bone_meal, dropper);
        // `empty`: `setBlockAndUpdate`, `gameEvent(BLOCK_CHANGE, Context.of(body, state))`.
        state = state.set(LEVEL, 0);
        t.cx.actions
            .push(WorldAction::SetBlock(pos, state, crate::level::update::ALL));
        crate::mob::living::post_game_event(t, events.block_change, center, Some(state));
        play_block_sound(t, pos, names::sound_event::BLOCK_COMPOSTER_EMPTY, false);
    }
    let original = state;
    let mut total = 20;
    let mut seen = [0i32; 2];
    let mut temp = state;
    let mut done = false;
    for i in (0..8).rev() {
        if total <= 0 || done {
            break;
        }
        let stack = state_mut(t.mob()).merchant.inventory[i].clone();
        let Some(idx) = COMPOSTABLE
            .iter()
            .position(|&c| c == stack.item && !stack.is_empty())
        else {
            continue;
        };
        let size = stack.count;
        let count = seen[idx] + size;
        seen[idx] = count;
        let use_items = (count - 10).min(total).min(size);
        if use_items <= 0 {
            continue;
        }
        total -= use_items;
        for _ in 0..use_items {
            // `ComposterBlock.insertItem`: the item's `compostable` layers (`addLayer`).
            let level = temp.get(LEVEL).unwrap_or(0);
            let held = state_mut(t.mob()).merchant.inventory[i].clone();
            if level < 7
                && let Some(provider) =
                    crate::block::composter::compostable(t.level.game_data(), &held)
            {
                let layers = crate::block::composter::provider_at(
                    &provider,
                    t.level,
                    pos,
                    Some(t.id),
                    temp,
                    &mut *t.env.random,
                );
                // Cancelled, the villager keeps the item and tries the next one, as on Paper.
                let who = Some(t.id);
                let Some(layers) =
                    crate::hook_events::compost(t.level, t.ents, who, pos, &held, layers)
                else {
                    continue;
                };
                if layers > 0 {
                    let next = temp.set(LEVEL, level.saturating_add(layers).clamp(0, 7));
                    if !t.may_change_block(pos, next) {
                        continue;
                    }
                    temp = next;
                    t.cx.actions
                        .push(WorldAction::SetBlock(pos, temp, crate::level::update::ALL));
                    crate::mob::living::post_game_event(t, events.block_change, center, Some(temp));
                }
                let left = &mut state_mut(t.mob()).merchant.inventory[i];
                if left.item == held.item {
                    left.shrink(1);
                }
            }
            if temp.get(LEVEL).unwrap_or(0) == 7 {
                done = true;
                break;
            }
        }
    }
    t.cx.actions.push(WorldAction::LevelEvent(
        1500,
        pos,
        i32::from(temp != original),
    ));
}

pub fn behavior_tick(t: &mut Tick<'_, '_>, b: &mut Behavior, now: i64) {
    match b {
        Behavior::PanicTrigger => {
            if now % 100 == 0 {
                v::spawn_golem_if_needed(t, now, 3);
            }
        }
        Behavior::FollowTradingPlayer => follow_player(t),
        Behavior::GoToPotentialJobSite => {
            if let Some(g) = global_pos(t, M::PotentialJobSite) {
                bh::set_walk_and_look(t, Tracker::block(g.pos), SPEED, 1);
            }
        }
        Behavior::HarvestFarmland {
            target,
            next_ok,
            worked,
        } => harvest_tick(t, target, next_ok, worked, now),
        Behavior::UseBonemeal {
            crop,
            next_cycle,
            worked,
            ..
        } => {
            let Some(p) = *crop else {
                return;
            };
            if now >= *next_cycle && closer_to_center(p, t.pos(), 1.0) {
                let has =
                    v::count_item(&state(t.mob_ref()).merchant.inventory, items::BONE_MEAL.0) > 0;
                let valid = crop_growing(t.level.block(p));
                if has && valid {
                    v::remove_item_type(
                        &mut state_mut(t.mob()).merchant.inventory,
                        items::BONE_MEAL.0,
                        1,
                    );
                    t.cx.actions.push(WorldAction::BoneMeal(p));
                    t.cx.actions.push(WorldAction::LevelEvent(1505, p, 15));
                    *crop = pick_crop(t);
                    target_crop(t, *crop);
                    *next_cycle = now + 40;
                }
                *worked += 1;
            }
        }
        Behavior::ShowTrades {
            cycle,
            index,
            look_time,
        } => {
            let Some(target) = look_at_interaction_target(t) else {
                return;
            };
            find_items_to_display(t, target, look_time);
            let n = vs(t.mob_ref()).display_items.len();
            if n == 0 {
                set_held(t, ItemStack::EMPTY, 0.085);
                *look_time = (*look_time).min(40);
            } else if n >= 2 {
                *cycle += 1;
                if *cycle >= 40 {
                    *index += 1;
                    *cycle = 0;
                    if usize::try_from(*index).unwrap_or(0) > n - 1 {
                        *index = 0;
                    }
                    let item =
                        vs(t.mob_ref()).display_items[usize::try_from(*index).unwrap_or(0)].clone();
                    set_held(t, item, 0.0);
                }
            }
            *look_time -= 1;
        }
        Behavior::GiveGift { given, since, .. } => {
            let Some(hero) = nearest_hero(t) else {
                return;
            };
            brain(t).set(M::LookTarget, MemValue::Look(Tracker::entity(hero, true)));
            let near = t.ents.store.get(hero).is_some_and(|e| {
                let p = e.pos();
                closer_than_block(t.block_pos(), BlockPos::containing(p.x, p.y, p.z), 5.0)
            });
            if near {
                if now - *since > 20 {
                    throw_gift(t, hero);
                    *given = true;
                }
            } else {
                bh::set_walk_and_look(t, Tracker::entity(hero, false), 0.5, 5);
            }
        }
        Behavior::JumpOnBed {
            time_to_reach,
            jumps,
            cooldown,
            ..
        } => {
            if !on_or_over_bed(t) {
                *time_to_reach -= 1;
            } else if *cooldown > 0 {
                *cooldown -= 1;
            } else if is_jumpable(t, t.block_pos()) {
                t.mob().jump = true;
                *jumps -= 1;
                *cooldown = 5;
            }
        }
        Behavior::TradeWithVillager => trade_tick(t, now),
        Behavior::MakeLove { birth } => {
            let Some(target) = brain_ref(t).entity(M::BreedTarget) else {
                return;
            };
            if bh::dist_sqr(t, target) > 5.0 {
                return;
            }
            bh::lock_gaze_and_walk_to_each_other(t, target, 0.5, 2);
            if now >= *birth {
                v::eat_and_digest(t.mob());
                if let Some(m) = t.ents.mob_mut(target) {
                    v::eat_and_digest(m);
                }
                give_birth(t, target);
            } else if t.mob().random.next_int_bounded(35) == 0 {
                v::entity_event(t, target, 12);
                let me = t.id;
                v::entity_event(t, me, 12);
            }
        }
        Behavior::Celebrate => celebrate_tick(t),
        _ => {}
    }
}

/// `CelebrateVillagersSurvivedRaid.tick`: sounds and fireworks.
fn celebrate_tick(t: &mut Tick<'_, '_>) {
    if t.mob().random.next_int_bounded(100) == 0 {
        v::make_sound(t, names::sound_event::ENTITY_VILLAGER_CELEBRATE);
    }
    if t.mob().random.next_int_bounded(200) == 0 && no_blocks_above(t, t.block_pos()) {
        // A rocket of a random dye colour and flight duration from the eyes.
        let r = &mut t.mob().random;
        let color = r.next_int_bounded(16);
        let flight = r.next_int_bounded(3);
        let stack = crate::recipe::celebration_rocket(color, flight);
        let p = t.pos();
        let at = hybrid_base::Vec3::new(p.x, t.eye_y(), p.z);
        let me = t.id;
        Game::spawn_rocket(
            &t.level.seeds,
            t.ents,
            t.level.network_ids(),
            Some(me),
            at,
            &stack,
            None,
            None,
        );
    }
}

/// `HarvestFarmland.tick`.
fn harvest_tick(
    t: &mut Tick<'_, '_>,
    target: &mut Option<BlockPos>,
    next_ok: &mut i64,
    worked: &mut i32,
    now: i64,
) {
    if target.is_some_and(|p| !closer_to_center(p, t.pos(), 1.0)) {
        return;
    }
    if let Some(p) = *target
        && now > *next_ok
    {
        let block = t.level.block(p);
        let below = t.level.block(p.offset(0, -1, 0));
        if crop_at_max(block) && t.may_change_block(p, BlockState::AIR) {
            // `destroyBlock(pos, true, body)`.
            let me = t.id;
            t.cx.actions.push(WorldAction::DestroyBlockBy(p, true, me));
        }
        if block.is_air()
            && is_farmland(below)
            && v::has_farm_seeds(t.level.game_data(), t.mob_ref())
        {
            for i in 0..8 {
                let stack = state(t.mob_ref()).merchant.inventory[i].clone();
                if stack.is_empty() {
                    continue;
                }
                let plantable = t.level.game_data().is_some_and(|d| {
                    d.tags.item(
                        stack.item,
                        hybrid_data::tags::item::VILLAGER_PLANTABLE_SEEDS,
                    )
                });
                let Some(block) = seed_block(stack.item).filter(|_| plantable) else {
                    continue;
                };
                let Some(place) = t.may_place(p, block) else {
                    continue;
                };
                t.cx.actions
                    .push(WorldAction::SetBlock(p, place, crate::level::update::ALL));
                let center = Vec3::new(
                    f64::from(p.x) + 0.5,
                    f64::from(p.y) + 0.5,
                    f64::from(p.z) + 0.5,
                );
                let event = crate::game_events::events().block_place;
                crate::mob::living::post_game_event(t, event, center, Some(place));
                play_block_sound(t, p, names::sound_event::ITEM_CROP_PLANT, true);
                let inv = &mut state_mut(t.mob()).merchant.inventory;
                inv[i].shrink(1);
                if inv[i].is_empty() {
                    inv[i] = ItemStack::EMPTY;
                }
                break;
            }
        }
        if crop_growing(block) {
            vs_mut(t.mob()).farmland.retain(|&f| f != p);
            *target = pick_farmland(t);
            if let Some(n) = *target {
                *next_ok = now + 20;
                let br = brain(t);
                br.set(M::WalkTarget, MemValue::Walk(WalkTarget::block(n, 0.5, 1)));
                br.set(M::LookTarget, MemValue::Look(Tracker::block(n)));
            }
        }
    }
    *worked += 1;
}

/// `ShowTradesToPlayer.findItemsToDisplay`.
fn find_items_to_display(t: &mut Tick<'_, '_>, player: EntityId, look_time: &mut i32) {
    let held = t
        .ents
        .player(player)
        .map(|p| p.inventory.selected_item().clone())
        .unwrap_or_default();
    let changed = match &vs(t.mob_ref()).shown_player_stack {
        None => true,
        Some(s) => s.item != held.item || s.is_empty() != held.is_empty(),
    };
    if !changed {
        return;
    }
    let vv = vs_mut(t.mob());
    vv.shown_player_stack = Some(held.clone());
    vv.display_items.clear();
    if held.is_empty() {
        return;
    }
    let offers = state(t.mob_ref())
        .merchant
        .offers
        .clone()
        .unwrap_or_default();
    let shown: Vec<ItemStack> = offers
        .0
        .iter()
        .filter(|o| {
            !o.is_out_of_stock()
                && (o.cost_a().item == held.item
                    || (!o.cost_b().is_empty() && o.cost_b().item == held.item))
        })
        .map(|o| o.result.clone())
        .collect();
    if !shown.is_empty() {
        *look_time = 900;
        let first = shown[0].clone();
        vs_mut(t.mob()).display_items = shown;
        set_held(t, first, 0.0);
    }
}

/// `GiveGiftToHero.throwGift`.
fn throw_gift(t: &mut Tick<'_, '_>, hero: EntityId) {
    let table = if t.mob_ref().baby {
        names::loot_table::GAMEPLAY_HERO_OF_THE_VILLAGE_BABY_GIFT.to_owned()
    } else {
        match prof(t) {
            profession::NONE | profession::NITWIT => {
                names::loot_table::GAMEPLAY_HERO_OF_THE_VILLAGE_UNEMPLOYED_GIFT.to_owned()
            }
            p => format!(
                "minecraft:gameplay/hero_of_the_village/{}_gift",
                v::profession_name(p)
            ),
        }
    };
    let items = crate::mob::fam::brainy::gift_loot(t, &table);
    let Some(target) = bh::entity_pos(t, hero) else {
        return;
    };
    for stack in items {
        v::throw_item(t, stack, target);
    }
}

/// `TradeWithVillager.tick`.
fn trade_tick(t: &mut Tick<'_, '_>, now: i64) {
    let Some(target) = brain_ref(t).entity(M::InteractionTarget) else {
        return;
    };
    if bh::dist_sqr(t, target) > 5.0 {
        return;
    }
    bh::lock_gaze_and_walk_to_each_other(t, target, 0.5, 2);
    v::gossip(t, target, now);
    if !t.exists() {
        return;
    }
    let farmer = prof(t) == profession::FARMER;
    let target_wants_food = t.ents.mob(target).is_some_and(v::wants_more_food);
    let Some(to) = bh::entity_pos(t, target) else {
        return;
    };
    if v::has_excess_food(t.mob_ref()) && (farmer || target_wants_food) {
        throw_half_stack(t, |s| v::stack_villager_food(s).is_some(), to);
    }
    if farmer && v::count_item(&state(t.mob_ref()).merchant.inventory, items::WHEAT.0) > 32 {
        throw_half_stack(t, |s| s.item == items::WHEAT.0, to);
    }
    let trades = vs(t.mob_ref()).willing_trades.clone();
    if !trades.is_empty()
        && state(t.mob_ref())
            .merchant
            .inventory
            .iter()
            .any(|s| !s.is_empty() && trades.contains(&s.item))
    {
        throw_half_stack(t, |s| trades.contains(&s.item), to);
    }
}

/// `TradeWithVillager.throwHalfStack`.
fn throw_half_stack(t: &mut Tick<'_, '_>, pred: impl Fn(&ItemStack) -> bool, to: Vec3) {
    let mut thrown = ItemStack::EMPTY;
    {
        let inv = &mut state_mut(t.mob()).merchant.inventory;
        for s in inv.iter_mut() {
            if s.is_empty() || !pred(s) {
                continue;
            }
            let max = crate::item::max_stack_size(s);
            let count = if s.count > max / 2 {
                s.count / 2
            } else if s.count > 24 {
                s.count - 24
            } else {
                continue;
            };
            thrown = s.split(count);
            break;
        }
    }
    v::throw_item(t, thrown, to);
}

/// `VillagerMakeLove.tryToGiveBirth`.
fn give_birth(t: &mut Tick<'_, '_>, partner: EntityId) {
    let center = t.block_pos();
    // `takeVacantBed`: the first free bed the villager can reach.
    let candidates = t
        .ents
        .poi
        .in_range(|ty| ty == PoiType::Home, center, 48, Occupancy::HasSpace);
    let mut bed = None;
    for r in candidates {
        let path = crate::mob::nav::create_path_to(t, r.pos, r.ty.valid_range());
        if path.is_some_and(|p| p.reached) {
            bed = Some(r.pos);
            break;
        }
    }
    let Some(bed) = bed else {
        v::entity_event(t, partner, 13);
        let me = t.id;
        v::entity_event(t, me, 13);
        return;
    };
    t.ents.poi.acquire(bed);
    match v::breed(t, partner) {
        Some(child) => {
            let g = here(t, bed);
            if let Some(b) = t.ents.mob_mut(child).and_then(|m| m.brain.as_deref_mut()) {
                b.set(M::Home, MemValue::GlobalPos(g));
            }
        }
        None => {
            t.ents.poi.release(bed);
        }
    }
}

#[cfg(test)]
mod tests;
