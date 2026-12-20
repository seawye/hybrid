//! The activation range (`performance.activation-range.*`, off in the Vanilla profile): mobs
//! farther than their group's range from every player are inactive. An inactive mob gets a
//! full tick only every 20th tick (staggered by its network id); in between it only ages
//! ([`age`]) and, with the goal selector throttle, chooses goals now and then ([`super::think`]).
//!
//! Immunities keep mobs active that are busy with something a player may care about: fresh
//! mobs, leashed, burning or just hurt ones at once; mobs in water, falling, riding or ridden,
//! with a target, recently attacked, in love, and panicking or working villagers from the
//! check every 20 ticks of inactivity. The wake-up plan lets a capped number of long inactive
//! mobs per group and tick run fully for a while, so breeders and villages still progress.
//!
//! The players come from a [`NearbyPlayers`] index of the world (or region) by chunk, so a
//! mob's check costs one chunk lookup and the players around it.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use std::sync::OnceLock;

use hybrid_base::Vec3;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::brain::Activity;
use super::nearby::NearbyPlayers;
use super::spawn::Category;
use super::{Kind, MobData};
use crate::state::Entities;

pub use crate::state::mob::activation::{ActivationSettings, Dynamic, Group, WakeUp};

impl Group {
    /// Number of groups.
    pub const COUNT: usize = 7;

    /// The group of a kind; `None` for the kinds that always tick (the bosses).
    pub fn of(kind: Kind) -> Option<Group> {
        static GROUPS: OnceLock<Vec<Option<Group>>> = OnceLock::new();
        GROUPS
            .get_or_init(|| Kind::ALL.iter().map(|&k| Group::compute(k)).collect())
            .get(kind as usize)
            .copied()
            .flatten()
    }

    fn compute(kind: Kind) -> Option<Group> {
        Some(match kind {
            Kind::Wither | Kind::EnderDragon => return None,
            Kind::Villager | Kind::WanderingTrader => Group::Villagers,
            Kind::Ghast | Kind::Phantom | Kind::Blaze | Kind::Vex => Group::Flying,
            k if k.is_raider() => Group::Raiders,
            k => match Category::of(k.type_id()) {
                Some(
                    Category::WaterCreature
                    | Category::WaterAmbient
                    | Category::UndergroundWaterCreature
                    | Category::Axolotls,
                ) => Group::Water,
                Some(Category::Monster) => Group::Monsters,
                Some(Category::Creature | Category::Ambient) => Group::Animals,
                None if k.extends_monster() => Group::Monsters,
                None => Group::Misc,
            },
        })
    }
}

impl Dynamic {
    /// Ticks between the thinking ticks of a mob `distance_sqr` blocks² from the nearest
    /// player.
    pub fn interval(&self, distance_sqr: f64) -> u64 {
        let start = f64::from(self.start_distance);
        if distance_sqr < start * start {
            return 1;
        }
        let max = u64::from(self.max_interval.max(1));
        // Saturating float to integer: infinity (no player near) gives the maximum.
        let d = distance_sqr as u64;
        (d >> self.distance_shift.min(63)).clamp(1, max)
    }

    /// Blocks from a player beyond which the interval is the maximum.
    fn full_distance(self) -> f64 {
        let max = f64::from(self.max_interval.max(1));
        (max * f64::from(1u32 << self.distance_shift.min(16))).sqrt()
    }
}

/// Largest range: the index around a player reaches 8 chunks.
pub const MAX_RANGE: u16 = 128;

impl ActivationSettings {
    /// Whether any group has a range.
    pub fn enabled(&self) -> bool {
        self.ranges.iter().any(|&r| r > 0) || self.dynamic.is_some()
    }
}

/// What a mob does this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The full tick.
    Active,
    /// Only [`age`].
    Inactive,
    /// [`super::think`]: ageing and the goal and target selectors.
    Think,
    /// The full tick without the goal and target selectors and the brain (dynamic
    /// activation): the mob moves on with what it chose before.
    Throttled,
}

/// Ticks a mob stays immune after it was created or loaded (`tickCount`).
const FRESH_TICKS: i32 = 200;
/// Ticks between the full ticks of an inactive mob (and its immunity checks).
const INACTIVE_INTERVAL: u64 = 20;

/// The activation state of a world (or a region): the players by chunk and the wake-up
/// budgets of the tick.
#[derive(Debug)]
pub struct Activation {
    settings: ActivationSettings,
    nearby: NearbyPlayers,
    budget: [u16; Group::COUNT],
    now: u64,
}

impl Default for Activation {
    fn default() -> Self {
        Activation {
            settings: ActivationSettings::default(),
            nearby: NearbyPlayers::new(0, false),
            budget: [0; Group::COUNT],
            now: 0,
        }
    }
}

impl Activation {
    /// Starts world tick `now` with the players that activate mobs (no spectators).
    pub fn begin_tick(
        &mut self,
        settings: ActivationSettings,
        now: u64,
        players: &[(EntityId, Vec3)],
    ) {
        self.settings = settings;
        self.now = now;
        if !settings.enabled() {
            if !self.nearby.is_empty() {
                self.nearby.update(&[]);
            }
            return;
        }
        let mut max = f64::from(settings.ranges.iter().copied().max().unwrap_or(0));
        if let Some(d) = settings.dynamic {
            max = max.max(d.full_distance());
        }
        let max = max.min(f64::from(MAX_RANGE)).ceil() as i32;
        self.nearby.set_radius(max / 16 + 1);
        self.nearby.update(players);
        // One more wake-up per tick, saved up to the maximum: about one per tick on average.
        for (budget, wake) in self.budget.iter_mut().zip(&settings.wake_up) {
            *budget = budget.saturating_add(1).min(wake.max_per_tick);
        }
    }

    /// Whether the activation range is on this tick.
    #[inline]
    pub fn enabled(&self) -> bool {
        self.settings.enabled()
    }

    /// What mob `id` does this tick.
    pub fn check(&mut self, ents: &mut Entities, id: EntityId) -> Decision {
        let now = self.now;
        // A plugin's NPC is steered every tick (`npc_spawn`).
        if ents.npc(id).is_some() {
            return Decision::Active;
        }
        let Some(e) = ents.store.get(id) else {
            return Decision::Active;
        };
        let (pos, velocity, flags) = (e.pos(), e.velocity(), e.flags());
        let phase = u64::from(e.network_id().0.unsigned_abs());
        let leashed = ents.is_leashed(id);
        let riding = ents.vehicle_of(id).is_some() || !ents.passengers_of(id).is_empty();
        let Some(m) = ents.mob_mut(id) else {
            return Decision::Active;
        };
        let Some(group) = Group::of(m.kind) else {
            return Decision::Active;
        };
        let range = self.settings.ranges[group as usize].min(MAX_RANGE);
        let busy = m.tick_count < FRESH_TICKS
            || !m.is_alive()
            || m.hurt_time > 0
            || m.fire_ticks > 0
            || leashed
            // Path timeouts count world ticks. Pollination pauses navigation and steers
            // directly, even after the bee has stopped its path at the flower.
            || m.kind == Kind::Bee
                && (m.nav.is_in_progress()
                    || m.nav.move_queued
                    || super::fam::wildlife::bee::is_pollinating(m));
        if range == 0 {
            if busy {
                return Decision::Active;
            }
            return self.dynamic(m, group, pos, flags, velocity, riding, phase);
        }
        if now <= m.active_until {
            return Decision::Active;
        }
        if busy {
            m.active_until = now;
            return Decision::Active;
        }
        if self.nearby.any_within_xz(pos, f64::from(range)) {
            m.active_until = now;
            return self.dynamic(m, group, pos, flags, velocity, riding, phase);
        }
        // In step with Vanilla's full goal selector ticks, like the thinking ticks of
        // `dynamic`.
        if beat(m, phase).is_multiple_of(INACTIVE_INTERVAL) {
            let inactive_for = now - m.active_until;
            if let Some(ticks) = self.immunity(m, group, flags, velocity, riding, inactive_for) {
                m.active_until = now + ticks - 1;
                return Decision::Active;
            }
            let wake = self.settings.wake_up[group as usize];
            if wake.ticks > 0 && inactive_for >= u64::from(wake.every) {
                let budget = &mut self.budget[group as usize];
                if *budget > 0 {
                    *budget -= 1;
                    m.active_until = now + u64::from(wake.ticks) - 1;
                }
            }
            // The full tick of an inactive mob.
            return Decision::Active;
        }
        match self.settings.goal_throttle {
            Some(n) if n > 0 && (now + phase).is_multiple_of(u64::from(n)) => Decision::Think,
            _ => Decision::Inactive,
        }
    }

    /// Dynamic activation of an active mob that is not otherwise busy: whether it thinks this
    /// tick.
    #[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
    fn dynamic(
        &self,
        m: &MobData,
        group: Group,
        pos: Vec3,
        flags: EntityFlags,
        velocity: Vec3,
        riding: bool,
        phase: u64,
    ) -> Decision {
        let Some(d) = self.settings.dynamic else {
            return Decision::Active;
        };
        let start = f64::from(d.start_distance);
        let distance = self.nearby.nearest_distance_sqr(pos, start * start);
        let interval = d.interval(distance);
        if interval <= 1
            || beat(m, phase).is_multiple_of(interval.next_multiple_of(2))
            || Self::doing_something(m, group, flags, velocity, riding)
            || (group == Group::Villagers
                && m.brain
                    .as_ref()
                    .is_some_and(|b| b.is_active(Activity::Panic) || b.is_active(Activity::Work)))
        {
            return Decision::Active;
        }
        Decision::Throttled
    }

    /// The immunities of mobs in water, falling, riding or ridden, with a target, recently
    /// attacked or in love.
    fn doing_something(
        m: &MobData,
        group: Group,
        flags: EntityFlags,
        velocity: Vec3,
        riding: bool,
    ) -> bool {
        let falling = !flags.contains(EntityFlags::ON_GROUND) && velocity.y < 0.0;
        let attacked = (m.last_hurt_by_mob.is_some()
            && m.tick_count - m.last_hurt_by_mob_time < 100)
            || ((m.last_hurt_by_player.is_some() || m.last_hurt_by_remote.is_some())
                && m.last_hurt_by_player_time > 0);
        (group != Group::Water && m.fluids.in_water())
            || (falling && group != Group::Flying)
            || riding
            || m.target.is_some()
            || attacked
            || m.in_love > 0
    }

    /// Ticks an inactive mob stays active for what it is doing; `None`: it is idle.
    fn immunity(
        &self,
        m: &MobData,
        group: Group,
        flags: EntityFlags,
        velocity: Vec3,
        riding: bool,
        inactive_for: u64,
    ) -> Option<u64> {
        if Self::doing_something(m, group, flags, velocity, riding) {
            return Some(INACTIVE_INTERVAL);
        }
        if group == Group::Villagers
            && let Some(brain) = &m.brain
        {
            if self.settings.villager_panic && brain.is_active(Activity::Panic) {
                return Some(100);
            }
            let s = &self.settings;
            if s.villager_work_after > 0
                && s.villager_work_for > 0
                && inactive_for >= u64::from(s.villager_work_after)
                && brain.is_active(Activity::Work)
            {
                return Some(u64::from(s.villager_work_for));
            }
        }
        None
    }
}

/// `tickCount + id` of the mob's coming tick: `Mob.serverAiStep` runs the goal selectors
/// fully when it is even, so a mob that ticks fully only now and then must do so in such ticks,
/// else a mob out of step with the world's ticks would never choose a goal.
fn beat(m: &MobData, phase: u64) -> u64 {
    u64::try_from(m.tick_count).unwrap_or(0) + 1 + phase
}

/// What an inactive mob does every tick: `tickCount` and the age of animals go on, so babies
/// grow up and breeding cooldowns end in time (the change of size waits for the next full
/// tick), and so does the idle time of `Mob.serverAiStep` (`noActionTime`), so far idle mobs
/// despawn by chance as in Vanilla and leave room in the mob caps for new spawns.
pub fn age(m: &mut MobData) {
    if m.invulnerable_time > 0 {
        m.invulnerable_time -= 1;
    }
    m.tick_count += 1;
    if m.is_alive() && !m.no_ai {
        m.no_action_time += 1;
    }
    if m.kind.ageable() && m.is_alive() {
        if m.age < 0 && !m.age_locked {
            m.age += 1;
        } else if m.age > 0 {
            m.age -= 1;
        }
    }
}

/// Software prefetch for the next mobs to tick (#592): with thousands of mobs the tick waits
/// mostly on cache misses of their data, which is far larger than the caches. The tick order
/// follows the rows of the mob store until mobs are removed, so the rows after this one tick
/// next: the data of the mob two rows on, and the lists of the next one (whose data an earlier
/// call fetched, so reading their addresses does not wait). Only hints: behaviour is the same.
/// Called by the tick walk ([`crate::riding::TickWalk`]) for the entity it hands out next.
pub fn prefetch_ahead(ents: &Entities, id: EntityId) {
    use hybrid_base::prefetch::lines;
    let Some((row, mobs)) = ents
        .store
        .loc(id)
        .filter(|loc| crate::mob_kind::is_mob_kind(loc.kind))
        .map(|loc| (loc.kind_row, &ents.kinds.mobs))
    else {
        return;
    };
    if let Some(m) = mobs.get(row.wrapping_add(2)) {
        lines(m);
    }
    if let Some(m) = mobs.get(row.wrapping_add(1)) {
        lines(m.goals.slots.as_slice());
        lines(m.targets.slots.as_slice());
        m.effects.modifiers.prefetch();
        if let Some(b) = &m.brain {
            b.prefetch();
        }
    }
}

#[cfg(test)]
mod tests {
    use hybrid_world::entity::{NetworkId, NewEntity};

    use super::super::brain;
    use super::*;

    fn spawn(ents: &mut Entities, kind: Kind, nid: i32, x: f64) -> EntityId {
        let mut new = NewEntity::new(kind.type_id(), NetworkId(nid), 0, Vec3::new(x, 64.0, 0.0));
        new.flags = EntityFlags::ON_GROUND;
        let mut m = MobData::new(kind, 1);
        m.tick_count = 1000;
        ents.spawn_mob(new, m)
    }

    fn settings() -> ActivationSettings {
        let mut s = ActivationSettings {
            ranges: [32; Group::COUNT],
            villager_work_after: 100,
            villager_work_for: 20,
            villager_panic: true,
            ..ActivationSettings::default()
        };
        s.wake_up[Group::Animals as usize] = WakeUp {
            max_per_tick: 1,
            every: 1200,
            ticks: 100,
        };
        s
    }

    /// Active ticks of each of `ids` over ticks `from..from + 20`, starting each tick with one
    /// player at the origin 60 blocks up (any id: the index only keys by it).
    fn run(a: &mut Activation, ents: &mut Entities, ids: &[EntityId], from: u64) -> Vec<usize> {
        let player = [(ids[0], Vec3::new(0.0, 124.0, 0.0))];
        let mut active = vec![0; ids.len()];
        for now in from..from + 20 {
            a.begin_tick(settings(), now, &player);
            for (i, &id) in ids.iter().enumerate() {
                if a.check(ents, id) == Decision::Active {
                    active[i] += 1;
                }
                ents.mob_mut(id).unwrap().tick_count += 1;
            }
        }
        active
    }

    /// Mobs in range tick fully at any height; idle far ones once per 20 ticks; far animals in
    /// love, leashed mobs and working villagers stay active; the wake-up plan wakes one far
    /// animal per tick.
    #[test]
    fn farms_and_villagers_keep_working() {
        let mut ents = Entities::default();
        let near = spawn(&mut ents, Kind::Cow, 1, 20.0);
        let far = spawn(&mut ents, Kind::Cow, 2, 200.0);
        let in_love = spawn(&mut ents, Kind::Cow, 3, 210.0);
        let leashed = spawn(&mut ents, Kind::Sheep, 4, 220.0);
        let villager = spawn(&mut ents, Kind::Villager, 5, 230.0);
        ents.mob_mut(in_love).unwrap().in_love = 600;
        ents.set_leash(leashed, near);
        let mut brain = brain::Brain::default();
        brain.set_default_activity(Activity::Work);
        brain.use_default_activity();
        ents.mob_mut(villager).unwrap().brain = Some(Box::new(brain));
        let ids = [near, far, in_love, leashed, villager];
        let mut a = Activation::default();
        run(&mut a, &mut ents, &ids, 1000);
        // The villager works again only after 100 inactive ticks: 14 + its full tick.
        assert_eq!(run(&mut a, &mut ents, &ids, 1020), [20, 1, 20, 20, 15]);
        // Two far animals inactive for longer than `every` with the same beat (full tick at
        // 2417): one wake-up per tick, so the cow wakes for 2417..2420 and the pig only ticks.
        let pig = spawn(&mut ents, Kind::Pig, 22, 240.0);
        assert_eq!(run(&mut a, &mut ents, &[far, pig], 2400), [3, 1]);
        assert_eq!(ents.mob(far).unwrap().active_until, 2417 + 99);
        assert_eq!(ents.mob(pig).unwrap().active_until, 0);
    }

    /// An inactive mob's idle time grows every tick like Vanilla's, so a far idle monster may
    /// despawn after 600 ticks instead of keeping its place in the mob cap.
    #[test]
    fn inactive_mobs_stay_idle_like_vanilla() {
        let mut ents = Entities::default();
        let zombie = spawn(&mut ents, Kind::Zombie, 1, 100.0);
        let m = ents.mob_mut(zombie).unwrap();
        for _ in 0..601 {
            age(m);
        }
        assert_eq!(m.no_action_time, 601);
        m.no_ai = true;
        age(m);
        assert_eq!(m.no_action_time, 601);
    }

    #[test]
    fn distant_bee_reaches_flower_and_returns_to_nest_with_nectar() {
        use crate::mob::{self, fam::SpawnReason, fam::wildlife};
        use hybrid_base::BlockPos;
        use hybrid_data::block::ids;

        let mut level = crate::level::tests::flat_level();
        let nest = BlockPos::new(1, -58, 2);
        let flower = BlockPos::new(6, -60, 2);
        level.set_block_and_update(nest, ids::BEE_NEST.default_state());
        level.set_block_and_update(flower, ids::POPPY.default_state());
        let mut bee = MobData::new(Kind::Bee, 11);
        bee.tick_count = FRESH_TICKS - 5;
        wildlife::st_mut(&mut bee).cooldown_flower = 0;
        wildlife::bee::set_hive_pos(&mut bee, Some(nest));
        let at = Vec3::new(2.4, -57.8, 2.5);
        let id = mob::spawn::add_mob(&mut level, bee, at, 0.0, SpawnReason::Natural);
        let mut activation = Activation::default();
        let mut rules = settings();
        rules.goal_throttle = Some(10);
        let player = [(id, at + Vec3::new(0.0, 0.0, 40.0))];
        crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
            cx.path_budget = u64::MAX;
            for now in 1..=600 {
                env.game_time += 1;
                activation.begin_tick(rules, now, &player);
                match activation.check(ents, id) {
                    Decision::Active => mob::tick(level, ents, env, cx, id),
                    Decision::Think => mob::think(level, ents, env, cx, id),
                    Decision::Inactive => age(ents.mob_mut(id).unwrap()),
                    Decision::Throttled => unreachable!(),
                }
                if ents.mob(id).unwrap().removed {
                    break;
                }
            }
        });
        let hive = crate::block::beehive::hive(&level, nest).unwrap();
        assert_eq!(hive.flower_pos, Some(flower));
        assert_eq!(hive.stored.len(), 1);
        assert!(hive.stored[0].entity_data.get_bool_or("HasNectar", false));
    }

    /// A throttled mob thinks only in ticks where Vanilla's goal selectors run fully
    /// (`(tickCount + id) % 2 == 0`), whatever its tick count is out of step with the world's:
    /// a mob that thought in the other ticks never chose a goal (mob farms stood still).
    #[test]
    fn dynamic_thinking_ticks_run_the_goal_selectors() {
        let mut ents = Entities::default();
        let even = spawn(&mut ents, Kind::Zombie, 7, 0.0);
        let odd = spawn(&mut ents, Kind::Zombie, 9, 4.0);
        ents.mob_mut(odd).unwrap().tick_count += 1;
        let rules = ActivationSettings {
            dynamic: Some(Dynamic {
                start_distance: 12,
                max_interval: 20,
                distance_shift: 8,
            }),
            ..ActivationSettings::default()
        };
        // 32 blocks above: every 4th tick.
        let player = [(even, Vec3::new(2.0, 96.0, 0.0))];
        let mut a = Activation::default();
        let mut thought = [0, 0];
        for now in 1000..1040 {
            a.begin_tick(rules, now, &player);
            for (i, id) in [even, odd].into_iter().enumerate() {
                let decision = a.check(&mut ents, id);
                let m = ents.mob_mut(id).unwrap();
                m.tick_count += 1;
                let nid = if i == 0 { 7 } else { 9 };
                if decision == Decision::Active {
                    assert_eq!((m.tick_count + nid) % 2, 0, "thinks in a selector tick");
                    thought[i] += 1;
                } else {
                    assert_eq!(decision, Decision::Throttled);
                }
            }
        }
        assert_eq!(thought, [10, 10]);
    }

    /// The performance values: every tick within 16 blocks, every 2nd at 24, every 4th at 32,
    /// every 20th from 72 blocks and without a player near.
    #[test]
    fn dynamic_interval_by_distance() {
        let d = Dynamic {
            start_distance: 12,
            max_interval: 20,
            distance_shift: 8,
        };
        let at = |blocks: f64| d.interval(blocks * blocks);
        assert_eq!(
            [at(5.0), at(16.0), at(24.0), at(32.0), at(72.0), at(200.0)],
            [1, 1, 2, 4, 20, 20]
        );
        assert_eq!(d.interval(f64::INFINITY), 20);
    }
}
