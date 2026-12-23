//! Evaluation of tables, pools, entries and conditions.

use super::{
    CONTENTS_OVERFLOW, Candidate, Cond, EntityTarget, Entry, EntryKind, Eval, FloatRange, Func,
    IntRange, ItemPredicate, ItemSet, Leaf, MAX_DEPTH, Pool, Table, TableRef, all_component_types,
    any_enchantment, block_matches, entry_weight,
};
use hybrid_base::Vec3;
use hybrid_data::item::ITEMS;
use hybrid_data::names;
use hybrid_protocol::item::ItemStack;

impl<'t> Eval<'t, '_> {
    pub(super) fn enter(&mut self) -> bool {
        if self.depth >= MAX_DEPTH {
            log::warn!("loot tables: references nested deeper than {MAX_DEPTH}; ignored");
            return false;
        }
        self.depth += 1;
        true
    }

    pub(super) fn table(&mut self, game_data: Option<&crate::GameData>, table: &'t Table) {
        if !self.enter() {
            return;
        }
        let mark = self.post.len();
        if let Some(m) = &table.modifier {
            self.post.push(m);
        }
        for pool in &table.pools {
            self.pool(game_data, pool);
        }
        self.post.truncate(mark);
        self.depth -= 1;
    }

    fn pool(&mut self, game_data: Option<&crate::GameData>, pool: &'t Pool) {
        if let Some(c) = &pool.condition
            && !self.test(game_data, c)
        {
            return;
        }
        let mark = self.post.len();
        if let Some(m) = &pool.modifier {
            self.post.push(m);
        }
        let rolls = self.int(game_data, &pool.rolls);
        let bonus = self.float(game_data, &pool.bonus_rolls);
        // `Mth.floor`; Rust's float to int cast saturates like Java's.
        let count = rolls.wrapping_add((bonus * self.ctx.luck).floor() as i32);
        for _ in 0..count {
            self.roll(game_data, pool);
        }
        self.post.truncate(mark);
    }

    /// `LootPool.addRandomItem`.
    fn roll(&mut self, game_data: Option<&crate::GameData>, pool: &'t Pool) {
        let mut candidates = Vec::new();
        let mut chain = Vec::new();
        for entry in &pool.entries {
            self.expand(game_data, entry, &mut chain, &mut candidates);
        }
        let total = candidates
            .iter()
            .fold(0i32, |sum, c| sum.wrapping_add(c.weight));
        if total == 0 || candidates.is_empty() {
            return;
        }
        if candidates.len() == 1 {
            if let Some(c) = candidates.pop() {
                self.create(game_data, &c);
            }
            return;
        }
        if total < 0 {
            // Java's `nextInt` throws for an overflowed total.
            return;
        }
        let mut index = self.rng.next_int(total);
        for c in &candidates {
            index = index.wrapping_sub(c.weight);
            if index < 0 {
                self.create(game_data, c);
                return;
            }
        }
    }

    /// `LootPoolEntryContainer.expand`: adds the entries `entry` yields; whether it succeeded.
    pub(super) fn expand(
        &mut self,
        game_data: Option<&crate::GameData>,
        entry: &'t Entry,
        chain: &mut Vec<&'t Func>,
        out: &mut Vec<Candidate<'t>>,
    ) -> bool {
        if let Some(c) = &entry.condition
            && !self.test(game_data, c)
        {
            return false;
        }
        let pushed = entry.modifier.as_ref().map(|m| chain.push(m)).is_some();
        let weight = entry_weight(entry, self.ctx.luck);
        let result = match &entry.kind {
            EntryKind::Item(_) | EntryKind::Empty | EntryKind::Dynamic(_) => {
                if weight > 0 {
                    out.push(Candidate {
                        leaf: Leaf::Entry(entry),
                        chain: chain.clone(),
                        weight,
                    });
                }
                true
            }
            EntryKind::Items {
                items,
                expand: true,
            } => {
                if weight > 0 {
                    for item in self.items_of(items) {
                        out.push(Candidate {
                            leaf: Leaf::Item(item),
                            chain: chain.clone(),
                            weight,
                        });
                    }
                }
                true
            }
            EntryKind::Tables {
                tables,
                expand: true,
            } => {
                if weight > 0 {
                    for table in tables {
                        out.push(Candidate {
                            leaf: Leaf::Table(table),
                            chain: chain.clone(),
                            weight,
                        });
                    }
                }
                true
            }
            EntryKind::Items { .. } | EntryKind::Tables { .. } => {
                if weight > 0 {
                    out.push(Candidate {
                        leaf: Leaf::Entry(entry),
                        chain: chain.clone(),
                        weight,
                    });
                }
                true
            }
            EntryKind::Alternatives(children) => {
                let mut any = false;
                for child in children {
                    if self.expand(game_data, child, chain, out) {
                        any = true;
                        break;
                    }
                }
                any
            }
            EntryKind::Sequence(children) => {
                let mut all = true;
                for child in children {
                    if !self.expand(game_data, child, chain, out) {
                        all = false;
                        break;
                    }
                }
                all
            }
            EntryKind::Group(children) => {
                for child in children {
                    self.expand(game_data, child, chain, out);
                }
                true
            }
        };
        if pushed {
            chain.pop();
        }
        result
    }

    /// The items of a set, in id order for tags.
    fn items_of(&self, items: &ItemSet) -> Vec<u16> {
        match items {
            ItemSet::Items(ids) => ids.to_vec(),
            ItemSet::Tag(tag) => (0..ITEMS.len())
                .filter_map(|i| u16::try_from(i).ok())
                .filter(|&i| (self.ctx.item_in_tag)(i, tag))
                .collect(),
        }
    }

    /// After a failed evaluation: drops what it put out since `mark` and gives the error
    /// ([`CONTENTS_OVERFLOW`]), where Vanilla's evaluation throws.
    pub(super) fn drop_failed(&mut self, mark: usize) -> Result<(), String> {
        if !self.failed {
            return Ok(());
        }
        log::warn!("loot: {CONTENTS_OVERFLOW}; the evaluation drops nothing");
        self.out.truncate(mark);
        Err(CONTENTS_OVERFLOW.to_owned())
    }

    /// `LootPoolEntry.createItemStack`.
    pub(super) fn create(
        &mut self,
        game_data: Option<&crate::GameData>,
        candidate: &Candidate<'t>,
    ) {
        let mark = self.post.len();
        self.post.extend(candidate.chain.iter().copied());
        match candidate.leaf {
            Leaf::Item(item) => self.emit(game_data, ItemStack::new(item, 1)),
            Leaf::Table(table) => self.nested(game_data, table),
            Leaf::Entry(entry) => match &entry.kind {
                EntryKind::Item(item) => self.emit(game_data, ItemStack::new(*item, 1)),
                EntryKind::Items { items, .. } => {
                    for item in self.items_of(items) {
                        self.emit(game_data, ItemStack::new(item, 1));
                    }
                }
                EntryKind::Tables { tables, .. } => {
                    for table in tables {
                        self.nested(game_data, table);
                    }
                }
                EntryKind::Dynamic(name) if &**name == "minecraft:sherds" => {
                    // `DecoratedPotBlock.getDrops`: left, back, front, right.
                    let decorations = self
                        .ctx
                        .block_entity
                        .and_then(|f| f(hybrid_protocol::components::ids::POT_DECORATIONS));
                    if let Some(value) = decorations {
                        for stack in hybrid_item::components::sherds_of(&value) {
                            self.emit(game_data, stack);
                        }
                    }
                }
                _ => {}
            },
        }
        self.post.truncate(mark);
    }

    fn nested(&mut self, game_data: Option<&crate::GameData>, table: &'t TableRef) {
        let tables = self.tables;
        match table {
            TableRef::Named(name) => {
                if let Some(t) = tables
                    .by_name
                    .get(name)
                    .and_then(|&i| tables.tables.get(usize::try_from(i).ok()?))
                {
                    self.table(game_data, t);
                }
            }
            TableRef::Inline(t) => self.table(game_data, t),
        }
    }

    /// Passes a new stack through the pending modifiers into the output, split by max stack
    /// size (`LootTable.createStackSplitter`).
    fn emit(&mut self, game_data: Option<&crate::GameData>, mut stack: ItemStack) {
        for i in (0..self.post.len()).rev() {
            if let Some(&f) = self.post.get(i) {
                self.apply(game_data, f, &mut stack);
            }
        }
        if self.failed {
            return;
        }
        if stack.is_empty() {
            if self.keep_empty {
                self.out.push(ItemStack::default());
            }
            return;
        }
        let max = hybrid_item::item::max_stack_size(&stack).max(1);
        if stack.count < max {
            self.out.push(stack);
            return;
        }
        let mut count = stack.count;
        while count > 0 {
            let n = count.min(max);
            self.out.push(stack.with_count(n));
            count -= n;
        }
    }

    pub(super) fn test(&mut self, game_data: Option<&crate::GameData>, cond: &'t Cond) -> bool {
        match cond {
            Cond::Ref(i) => self.test_ref(game_data, *i),
            Cond::Const(b) => *b,
            Cond::Inverted(c) => !self.test(game_data, c),
            Cond::AnyOf(terms) => terms.iter().any(|c| self.test(game_data, c)),
            Cond::AllOf(terms) => terms.iter().all(|c| self.test(game_data, c)),
            Cond::SurvivesExplosion => match self.ctx.explosion_radius {
                Some(radius) => self.rng.next_float() <= 1.0 / radius,
                None => true,
            },
            Cond::RandomChance(chance) => {
                let chance = self.float(game_data, chance);
                self.rng.next_float() < chance
            }
            Cond::TableBonus {
                enchantment,
                chances,
            } => {
                let level = usize::try_from((self.ctx.enchantment_level)(enchantment)).unwrap_or(0);
                let chance = chances
                    .get(level.min(chances.len().saturating_sub(1)))
                    .copied()
                    .unwrap_or(0.0);
                self.rng.next_float() < chance
            }
            Cond::MatchTool(None) => self.ctx.tool.is_some(),
            Cond::MatchTool(Some(p)) => self
                .ctx
                .tool
                .is_some_and(|tool| self.item_matches(p, tool, self.ctx.enchantment_level)),
            Cond::MatchBlock(p) => self.ctx.block_state.is_some_and(|state| {
                block_matches(game_data, p, state, self.tables.block_tags.as_deref())
            }),
            // Without level access the neighbour is assumed to be as Vanilla left it.
            Cond::LocationBlock([dx, dy, dz], p) => self.ctx.neighbour.is_none_or(|at| {
                at(*dx, *dy, *dz).is_some_and(|s| {
                    block_matches(game_data, p, s, self.tables.block_tags.as_deref())
                })
            }),
            Cond::Biome(biomes, full) => match (self.ctx.origin, self.ctx.biome) {
                (Some(_), Some(biome)) => biomes.iter().any(|b| biome(b)),
                (Some(o), None) => match (full, self.ctx.world) {
                    (Some(full), Some(world)) => {
                        let ([dx, dy, dz], p) = &**full;
                        world.location_matches(
                            p,
                            Vec3::new(
                                o.x + f64::from(*dx),
                                o.y + f64::from(*dy),
                                o.z + f64::from(*dz),
                            ),
                        )
                    }
                    _ => false,
                },
                (None, _) => false,
            },
            Cond::ThisPresent => {
                self.ctx.this_present || self.ctx.this_entity.is_some() || self.ctx.entity.is_some()
            }
            Cond::Entity(target, p, full) => self.test_entity(*target, p, full.as_deref()),
            Cond::KilledByPlayer => self
                .ctx
                .entity
                .is_some_and(|e| e.last_damage_player.is_some()),
            Cond::EntityFull(target, p) => match (self.ctx.world, self.ctx.entity_of(*target)) {
                (Some(world), Some(id)) => world.entity_matches(id, p, self.ctx.origin),
                _ => false,
            },
            Cond::LocationFull([dx, dy, dz], p) => match (self.ctx.world, self.ctx.origin) {
                (Some(world), Some(o)) => world.location_matches(
                    p,
                    Vec3::new(
                        o.x + f64::from(*dx),
                        o.y + f64::from(*dy),
                        o.z + f64::from(*dz),
                    ),
                ),
                _ => false,
            },
            Cond::ToolFull(p) => match (self.ctx.world, self.ctx.tool) {
                (Some(world), Some(tool)) => world.item_matches(p, tool),
                _ => false,
            },
            Cond::Time {
                clock,
                period,
                value,
            } => self.test_time(game_data, clock, *period, value),
            Cond::EnvironmentDiscrete(attribute, value) => {
                self.test_environment_discrete(*attribute, value)
            }
            Cond::MatchBlockFull(p) => self.test_match_block_full(p),
            Cond::EnvironmentFloat(attribute, value) => {
                let actual = match self.ctx.environment {
                    Some(env) => env(*attribute, self.ctx.origin),
                    None => crate::environment::FLOAT_ATTRIBUTES
                        .get(usize::from(*attribute))
                        .map_or(0.0, |a| a.default),
                };
                actual.to_bits() == value.to_bits() || (actual.is_nan() && value.is_nan())
            }
            Cond::Weather {
                raining,
                thundering,
            } => self.ctx.weather.is_some_and(|(rain, thunder)| {
                raining.is_none_or(|r| r == rain) && thundering.is_none_or(|t| t == thunder)
            }),
            // `IntRangePredicate.test(context, provider)`: a line without bounds does not draw.
            Cond::IntValue(value, test) => {
                if let IntRange::Line(None, None) = test {
                    true
                } else {
                    let v = self.int(game_data, value);
                    self.int_range_holds(game_data, test, v)
                }
            }
            Cond::FloatValue(value, test) => {
                if let FloatRange::Line(None, None) = test {
                    true
                } else {
                    let v = self.float(game_data, value);
                    self.float_range_holds(game_data, test, v)
                }
            }
            Cond::Scores(target, scores) => self.test_scores(game_data, *target, scores),
            Cond::DamageSource(p) => self.test_damage_source(p),
            Cond::EnchantedChance {
                enchantment,
                unenchanted,
                enchanted,
            } => self.test_enchanted_chance(enchantment, *unenchanted, enchanted),
        }
    }

    /// A named predicate ([`Cond::Ref`]).
    fn test_ref(&mut self, game_data: Option<&crate::GameData>, i: u32) -> bool {
        let tables = self.tables;
        let Some(c) = usize::try_from(i)
            .ok()
            .and_then(|i| tables.predicates.get(i))
        else {
            return false;
        };
        if !self.enter() {
            return false;
        }
        let result = self.test(game_data, c);
        self.depth -= 1;
        result
    }

    /// `entity_properties` ([`Cond::Entity`]).
    fn test_entity(
        &self,
        target: EntityTarget,
        p: &crate::predicate::EntityPredicate,
        full: Option<&crate::advancements::predicate::EntityPredicate>,
    ) -> bool {
        let Some(e) = self.ctx.entity else {
            // Block loot and the commands: the full predicate on the context's entity.
            return match (full, self.ctx.world, self.ctx.entity_of(target)) {
                (Some(full), Some(world), Some(id)) => {
                    world.entity_matches(id, full, self.ctx.origin)
                }
                _ => false,
            };
        };
        let facts = match target {
            EntityTarget::This => Some(e.this),
            EntityTarget::Attacker => e.attacker,
            EntityTarget::DirectAttacker => e.direct_attacker,
            EntityTarget::AttackingPlayer => e.last_damage_player,
            EntityTarget::TargetEntity | EntityTarget::InteractingEntity => None,
        };
        p.test(facts.as_ref(), e.tags, None)
    }

    /// `damage_source_properties` ([`Cond::DamageSource`]).
    fn test_damage_source(&self, p: &super::DamageSourceCheck) -> bool {
        // The light predicate fails for an entity the source lacks (`/loot … kill`: magic
        // damage without the attackers of the context), so the full ones see those it has.
        let full = |p: &Option<crate::advancements::predicate::EntityPredicate>, target| {
            p.as_ref()
                .is_none_or(|p| match (self.ctx.world, self.ctx.entity_of(target)) {
                    (Some(world), Some(id)) => world.entity_matches(id, p, self.ctx.origin),
                    _ => false,
                })
        };
        self.ctx.entity.is_some_and(|e| {
            e.source
                .as_ref()
                .is_some_and(|s| p.light.test(s, e.types, e.tags, None))
        }) && full(&p.direct, EntityTarget::DirectAttacker)
            && full(&p.cause, EntityTarget::Attacker)
    }

    /// `time_check` ([`Cond::Time`]).
    fn test_time(
        &mut self,
        game_data: Option<&crate::GameData>,
        clock: &str,
        period: Option<i64>,
        value: &'t IntRange,
    ) -> bool {
        let Some(mut time) = self.ctx.world.and_then(|w| w.clock_ticks(clock)) else {
            return false;
        };
        if let Some(period) = period {
            time = time.checked_rem(period).unwrap_or(time);
        }
        let time = time as i32;
        self.int_range_holds(game_data, value, time)
    }

    /// `environment_attribute_check` of a discrete attribute ([`Cond::EnvironmentDiscrete`]).
    fn test_environment_discrete(
        &self,
        attribute: u16,
        value: &crate::environment::Discrete,
    ) -> bool {
        let positional = crate::environment::DISCRETE_ATTRIBUTES
            .get(usize::from(attribute))
            .is_some_and(|a| a.positional);
        let at = if positional {
            match self.ctx.origin {
                Some(o) => Some(o),
                None => {
                    return *value == crate::environment::Discrete::default_of(attribute);
                }
            }
        } else {
            None
        };
        let actual = self
            .ctx
            .world
            .and_then(|w| w.environment(attribute, at))
            .unwrap_or_else(|| crate::environment::Discrete::default_of(attribute));
        actual == *value
    }

    /// `match_block` with block entity data ([`Cond::MatchBlockFull`]).
    fn test_match_block_full(&self, p: &crate::advancements::predicate::BlockPredicate) -> bool {
        match (self.ctx.world, self.ctx.block_state) {
            (Some(world), Some(state)) => {
                let nbt = self.ctx.block_entity_nbt.and_then(|f| f());
                let components: Option<Vec<(u16, Box<[u8]>)>> = self.ctx.block_entity.map(|f| {
                    all_component_types()
                        .filter_map(|t| f(t).map(|v| (t, v)))
                        .collect()
                });
                world.block_matches(p, state, nbt.as_ref(), components.as_deref())
            }
            _ => false,
        }
    }

    /// `entity_scores` ([`Cond::Scores`]).
    fn test_scores(
        &mut self,
        data: Option<&crate::GameData>,
        target: EntityTarget,
        scores: &'t [(Box<str>, IntRange)],
    ) -> bool {
        let Some(id) = self.ctx.entity_of(target) else {
            return false;
        };
        if self.ctx.score.is_none() && self.ctx.world.is_none() {
            return false;
        }
        for (objective, range) in scores {
            let Some(v) = self.entity_score(id, objective) else {
                return false;
            };
            if !self.int_range_holds(data, range, v) {
                return false;
            }
        }
        true
    }

    /// `random_chance_with_enchanted_bonus` ([`Cond::EnchantedChance`]).
    fn test_enchanted_chance(
        &mut self,
        enchantment: &str,
        unenchanted: f32,
        enchanted: &crate::enchant::LevelBased,
    ) -> bool {
        let level = self
            .ctx
            .entity
            .map_or(0, |e| (e.attacker_enchantment_level)(enchantment));
        let chance = if level > 0 {
            enchanted.calculate(level)
        } else {
            unenchanted
        };
        self.rng.next_float() < chance
    }

    /// `ItemPredicate.test(stack)`; `enchantment_level` gives the stack's level of an
    /// enchantment id.
    pub(super) fn item_matches(
        &self,
        p: &ItemPredicate,
        stack: &ItemStack,
        enchantment_level: &dyn Fn(&str) -> i32,
    ) -> bool {
        let (item, count) = if stack.is_empty() {
            (0, 0)
        } else {
            (stack.item, stack.count)
        };
        let item_ok = match &p.items {
            None => true,
            Some(ItemSet::Items(ids)) => ids.contains(&item),
            Some(ItemSet::Tag(tag)) => (self.ctx.item_in_tag)(item, tag),
        };
        item_ok
            && p.count.matches(count)
            && p.present.iter().all(|&id| stack.component(id).is_some())
            && p.enchantments.iter().all(|e| match &e.enchantments {
                Some(ids) => ids.iter().any(|id| {
                    let level = enchantment_level(id);
                    level != 0 && (e.levels.is_any() || e.levels.matches(level))
                }),
                None => any_enchantment(&hybrid_item::item::enchantments(stack), e.levels),
            })
            && (p.stored_enchantments.is_empty() || {
                let stored = hybrid_item::item::stored_enchantments(stack);
                p.stored_enchantments.iter().all(|e| match &e.enchantments {
                    Some(ids) => ids.iter().any(|id| {
                        let ids = (self.ctx.holder_set)(names::registry::ENCHANTMENT, id);
                        stored
                            .iter()
                            .any(|(s, level)| ids.contains(s) && e.levels.matches(*level))
                    }),
                    None => any_enchantment(&stored, e.levels),
                })
            })
    }

    /// The level of the enchantment `name` in the stack's `enchantments`.
    pub(super) fn stack_enchantment_level(&self, stack: &ItemStack, name: &str) -> i32 {
        let ids = (self.ctx.holder_set)(names::registry::ENCHANTMENT, name);
        hybrid_item::item::enchantments(stack)
            .into_iter()
            .find(|(e, _)| ids.contains(e))
            .map_or(0, |(_, level)| level)
    }

    /// The enchantment ids of an `options` holder set (every enchantment without one).
    pub(super) fn enchantment_options(&self, options: Option<&[Box<str>]>) -> Vec<u32> {
        match options {
            Some(entries) => entries
                .iter()
                .flat_map(|e| (self.ctx.holder_set)(names::registry::ENCHANTMENT, e))
                .collect(),
            None => self.ctx.enchanting.map_or_else(Vec::new, |e| {
                (0..e.list.len())
                    .filter_map(|i| u32::try_from(i).ok())
                    .collect()
            }),
        }
    }
}
