//! Drowning, freezing and curing conversions.

use super::super::level_event;
use super::{ZombieState, handle_attributes, villager_type_of_biome, zs, zs_mut};
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::equipment;
use crate::mob::fam::SpawnReason;
use crate::mob::{Kind, MobData, Tick};
use hybrid_base::BlockPos;
use hybrid_base::random::RandomSource;

/// `convertsInWater`: every zombie but drowned, zombie villagers and zombified piglins.
pub(super) fn converts_in_water(kind: Kind) -> bool {
    matches!(kind, Kind::Zombie | Kind::Husk | Kind::Frostbite)
}

/// `convertsWhenFreezing`: every zombie but frostbites, zombie villagers and zombified piglins.
pub(super) fn converts_when_freezing(kind: Kind) -> bool {
    matches!(kind, Kind::Zombie | Kind::Husk | Kind::Drowned)
}

/// One of the two `ConversionTracker`s of a zombie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Affliction {
    /// The eyes in water (`InWaterTime` 600, `DrownedConversionTime` 300).
    Drowning,
    /// In powder snow without freeze immune armor (`FreezingTime` 140,
    /// `FrostbiteConversionTime` 300).
    Freezing,
}

impl Affliction {
    /// `totalAfflictionTime` and `totalConversionTime`.
    fn times(self) -> (i32, i32) {
        match self {
            Affliction::Drowning => (600, 300),
            Affliction::Freezing => (140, 300),
        }
    }

    /// The NBT keys of the affliction time and the conversion time.
    pub fn tags(self) -> (&'static str, &'static str) {
        match self {
            Affliction::Drowning => ("InWaterTime", "DrownedConversionTime"),
            Affliction::Freezing => ("FreezingTime", "FrostbiteConversionTime"),
        }
    }

    /// Whether the kind has this tracker.
    pub fn applies(self, kind: Kind) -> bool {
        match self {
            Affliction::Drowning => converts_in_water(kind),
            Affliction::Freezing => converts_when_freezing(kind),
        }
    }

    /// `isAfflicted`.
    pub fn afflicted(self, data: Option<&hybrid_gamedata::GameData>, m: &MobData) -> bool {
        match self {
            Affliction::Drowning => m.fluids.eye_in_water,
            Affliction::Freezing => {
                m.in_powder_snow && !crate::mob::living::wears_freeze_immune(data, m)
            }
        }
    }

    /// The kind it becomes and the level event of the conversion.
    fn target(self, kind: Kind) -> (Kind, i32) {
        match (self, kind) {
            (Affliction::Drowning, Kind::Husk) => (Kind::Zombie, 1041),
            (Affliction::Drowning, Kind::Frostbite) => (Kind::Zombie, 1057),
            (Affliction::Drowning, _) => (Kind::Drowned, 1040),
            (Affliction::Freezing, Kind::Zombie) => (Kind::Frostbite, 1056),
            (Affliction::Freezing, _) => (Kind::Zombie, 1056),
        }
    }

    /// The tracker's state in the zombie state.
    pub fn state(self, z: &ZombieState) -> &Conversion {
        match self {
            Affliction::Drowning => &z.drowning,
            Affliction::Freezing => &z.freezing,
        }
    }

    fn state_mut(self, z: &mut ZombieState) -> &mut Conversion {
        match self {
            Affliction::Drowning => &mut z.drowning,
            Affliction::Freezing => &mut z.freezing,
        }
    }
}

pub use crate::state::mob::fam::undead::zombies::conversion::Conversion;

/// `Zombie.tick`'s trackers after `Monster.tick`: drowning, then freezing.
pub fn conversion_tick(t: &mut Tick<'_, '_>) {
    for which in [Affliction::Drowning, Affliction::Freezing] {
        if which.applies(t.mob_ref().kind) {
            tracker_tick(t, which);
        }
    }
}

/// `ConversionTracker.tick`.
fn tracker_tick(t: &mut Tick<'_, '_>, which: Affliction) {
    if !t.mob_ref().is_alive() || t.mob_ref().removed || t.mob_ref().no_ai {
        return;
    }
    let afflicted = which.afflicted(t.level.game_data(), t.mob_ref());
    let (total_affliction, total_conversion) = which.times();
    let c = which.state_mut(zs_mut(t.mob()));
    if afflicted {
        if c.converting {
            c.time -= 1;
            if c.time < 0 {
                convert(t, which);
            }
        } else {
            c.affliction += 1;
            if c.affliction >= total_affliction {
                c.time = total_conversion;
                c.converting = true;
                t.core_mut().mark_data_dirty();
            }
        }
    } else {
        c.affliction = -1;
        if c.converting {
            c.converting = false;
            t.core_mut().mark_data_dirty();
        }
    }
}

/// `ConversionTracker.doConversion`: zombie → drowned (event 1040) or frostbite (1056), husk
/// → zombie (1041 or 1056), frostbite → zombie (1057), drowned → zombie (1056); the new mob
/// gets `handleAttributes(CONVERSION)`.
fn convert(t: &mut Tick<'_, '_>, which: Affliction) {
    let (to, event) = which.target(t.mob_ref().kind);
    let reason = match which {
        Affliction::Drowning => crate::hooks::codes::transform_reason::DROWNED,
        Affliction::Freezing => crate::hooks::codes::transform_reason::FROZEN,
    };
    // `getCurrentDifficultyAt(converted.blockPosition())`: the converted mob is where this
    // one is.
    let special = crate::level::difficulty::at(t.level, t.block_pos()).special_multiplier();
    let Some(id) = super::super::convert_to(t, to, true, true, reason, |n| {
        let mut own = n.random.clone();
        handle_attributes(n, special, SpawnReason::Conversion, &mut own);
        n.random = own;
    }) else {
        return;
    };
    let silent = t.ents.mob(id).is_some_and(|m| m.silent);
    if !silent && let Some(p) = t.ents.store.get(id).map(|e| e.pos()) {
        level_event(t.cx, event, BlockPos::containing(p.x, p.y, p.z), 0);
    }
}

/// `ZombieVillager.tick`'s curing countdown.
pub(super) fn cure_tick(t: &mut Tick<'_, '_>) {
    if !t.mob_ref().is_alive() || !zs(t.mob_ref()).is_some_and(|z| z.curing) {
        return;
    }
    let amount = conversion_progress(t);
    let z = zs_mut(t.mob());
    if z.cure_time > 0 {
        z.cure_time -= amount;
    }
    if z.cure_time <= 0 {
        finish_curing(t);
    }
}

/// `getConversionProgress`: beds and iron bars nearby speed curing up.
fn conversion_progress(t: &mut Tick<'_, '_>) -> i32 {
    let mut amount = 1;
    if t.mob().random.next_float() < 0.01 {
        let p = t.pos();
        let (x, y, z) = (p.x as i32, p.y as i32, p.z as i32);
        let mut count = 0;
        'out: for xx in x - 4..x + 4 {
            for yy in y - 4..y + 4 {
                for zz in z - 4..z + 4 {
                    if count >= 14 {
                        break 'out;
                    }
                    let state = t.level.block(BlockPos::new(xx, yy, zz));
                    if crate::block::place::tags::SPEEDS_UP_ZOMBIE_VILLAGER_CURING
                        .has(t.level.game_data(), state)
                    {
                        if t.mob().random.next_float() < 0.3 {
                            amount += 1;
                        }
                        count += 1;
                    }
                }
            }
        }
    }
    amount
}

/// `finishConversion`: the zombie villager becomes a villager with its data, gossip, offers
/// and experience; the player who cured it gains reputation.
fn finish_curing(t: &mut Tick<'_, '_>) {
    let level_data = t.level.game_data();
    let Some(z) = zs(t.mob_ref()).cloned() else {
        return;
    };
    // `dropPreservedEquipment(!PREVENT_ARMOR_CHANGE)`: what the zombie villager picked up is
    // dropped; Curse of Binding items go into the villager's inventory slot of the slot's
    // index (`getIndex() + 300`) instead.
    let mut kept: Vec<(usize, ItemStack)> = Vec::new();
    let mut dropped: Vec<EquipmentSlot> = Vec::new();
    {
        let m = t.mob();
        for slot in equipment::SLOTS {
            let i = usize::from(slot.ordinal());
            let stack = &m.equipment.items[i];
            if stack.is_empty() {
                continue;
            }
            let bound = level_data.is_some_and(|d| d.prevents_armor_change(stack));
            if bound {
                let index = match slot {
                    EquipmentSlot::OffHand | EquipmentSlot::Legs => 1,
                    EquipmentSlot::Chest => 2,
                    EquipmentSlot::Head => 3,
                    _ => 0,
                };
                kept.push((index, stack.clone()));
            } else if m.equipment.drop_chances[i] > 1.0 {
                dropped.push(slot);
            }
        }
    }
    let silent = t.mob_ref().silent;
    let pos = t.block_pos();
    let drop_at = t.pos();
    // The zombie as `CURED_ZOMBIE_VILLAGER` sees it, before it is replaced.
    let zombie = z
        .cure_starter
        .and_then(|starter| t.ents.player_by_uuid(starter))
        .filter(|&player| {
            crate::advancements::view::listens(
                t.ents,
                player,
                crate::state::advancements::trigger::TriggerKind::CURED_ZOMBIE_VILLAGER,
            )
        })
        .and_then(|_| crate::advancements::view::snapshot(t.level.game_data(), t.ents, t.id));
    let Some(id) = super::super::convert_to(
        t,
        Kind::Villager,
        false,
        false,
        crate::hooks::codes::transform_reason::CURED,
        |v| {
            crate::mob::fam::village::villager::cured(
                t.level.game_data(),
                v,
                z.villager_type,
                z.profession,
                z.villager_level,
                z.data_finalized,
                &z.gossips.clone().unwrap_or_default(),
                z.offers.clone(),
                z.villager_xp,
            );
            let inv = &mut crate::mob::fam::village::state_mut(v).merchant.inventory;
            for (i, stack) in kept {
                if let Some(slot) = inv.get_mut(i) {
                    *slot = stack;
                }
            }
        },
    ) else {
        return;
    };
    // The dropped equipment (`setItemSlot(slot, EMPTY)` and `spawnAtLocation`), only once no
    // plugin refused the conversion and the villager is there.
    for slot in dropped {
        let (stack, equipped) = crate::equip::mob_swap_slot(t.mob(), slot, ItemStack::default());
        equipped.emit_to(t.ents, t.env.out, t.id);
        let (uuid, y_rot, velocity, item_random) = crate::seeds::new_item_entity(&t.level.seeds);
        t.env.out.push(crate::output::Effect::DropItem {
            dropper: None,
            random: item_random,
            uuid,
            pos: drop_at,
            velocity,
            y_rot,
            pickup_delay: 10,
            stack,
        });
    }
    // `finalizeSpawn(CONVERSION)`: the villager type of the biome unless final.
    if let Some(v) = t.ents.mob_mut(id)
        && !crate::mob::fam::village::villager::vs(v).data_finalized
    {
        let biome = crate::mob::fam::village::villager::biome_at(t.level, pos);
        let ty = hybrid_data::registry::VILLAGER_TYPE
            .id(villager_type_of_biome(&biome))
            .unwrap_or(0);
        let s = crate::mob::fam::village::villager::vs_mut(v);
        s.villager_type = ty;
        s.data_finalized = true;
    }
    // `Mob.finalizeSpawn`: the follow range bonus and left-handedness from the level random.
    let bonus = t.env.random.triangle(0.0, 0.114_850_000_000_000_01);
    let left_handed = t.env.random.next_float() < 0.05;
    if let Some(m) = t.ents.mob_mut(id) {
        m.attrs.follow_range *= 1.0 + bonus;
        m.nav.update_max_visited_nodes(m.attrs.follow_range);
        m.left_handed = left_handed;
    }
    if let Some(starter) = z.cure_starter
        && let Some(player) = t.ents.player_by_uuid(starter)
    {
        if let Some(zombie) = zombie
            && let Some(villager) =
                crate::advancements::view::snapshot(t.level.game_data(), t.ents, id)
            && let Some(p) = t.ents.player_mut(player)
        {
            p.advancements.trigger(
                crate::state::advancements::trigger::Event::CuredZombieVillager(zombie, villager),
            );
        }
        crate::mob::fam::village::villager::reputation_event(
            t.ents,
            crate::mob::fam::village::villager::ReputationEvent::ZombieVillagerCured,
            player,
            id,
        );
    }
    if !silent {
        level_event(t.cx, 1027, pos, 0);
    }
}

// --- Drowned --------------------------------------------------------------------------------
