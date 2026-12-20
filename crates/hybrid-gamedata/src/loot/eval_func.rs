//! Application of item modifiers to the generated stacks.

use super::{
    ComponentEdit, CopyOp, CopySource, Eval, Formula, Func, FuncKind, NbtSource,
    all_component_types, component_nbt, container_contents, copy_state, enchantment_component,
    merge_compound, next_int_between, read_stew_effects, set_additional_trade_cost,
    set_component_nbt, set_container_contents, set_enchantment, smelted, upgrade_enchantment,
};
use hybrid_data::item::ids as items;
use hybrid_data::names;
use hybrid_data::registry::qualify;
use hybrid_protocol::codec::{Reader, write_len};
use hybrid_protocol::components::ids;
use hybrid_protocol::item::ItemStack;

impl<'t> Eval<'t, '_> {
    pub(super) fn apply(
        &mut self,
        game_data: Option<&crate::GameData>,
        func: &'t Func,
        stack: &mut ItemStack,
    ) {
        if self.failed {
            return;
        }
        if let Some(c) = &func.condition
            && !self.test(game_data, c)
        {
            return;
        }
        match &func.kind {
            FuncKind::Ref(i) => {
                let tables = self.tables;
                if let Some(f) = usize::try_from(*i)
                    .ok()
                    .and_then(|i| tables.modifiers.get(i))
                    && self.enter()
                {
                    self.apply(game_data, f, stack);
                    self.depth -= 1;
                }
            }
            FuncKind::Sequence(funcs) => {
                for f in funcs {
                    self.apply(game_data, f, stack);
                    if self.failed {
                        return;
                    }
                }
            }
            FuncKind::SetCount { count, add } => {
                let base = if *add { get_count(stack) } else { 0 };
                stack.count = base.wrapping_add(self.int(game_data, count));
            }
            FuncKind::ApplyBonus {
                enchantment,
                formula,
            } => {
                let level = (self.ctx.enchantment_level)(enchantment);
                stack.count = self.bonus(formula, get_count(stack), level);
            }
            FuncKind::ExplosionDecay => {
                if let Some(radius) = self.ctx.explosion_radius {
                    let probability = 1.0 / radius;
                    let mut kept = 0i32;
                    for _ in 0..get_count(stack) {
                        if self.rng.next_float() <= probability {
                            kept += 1;
                        }
                    }
                    stack.count = kept;
                }
            }
            FuncKind::LimitCount { min, max } => {
                let min = min.as_ref().map(|m| self.int(game_data, m));
                let max = max.as_ref().map(|m| self.int(game_data, m));
                let value = get_count(stack);
                stack.count = match (min, max) {
                    (None, None) => value,
                    (None, Some(max)) => value.min(max),
                    (Some(min), None) => value.max(min),
                    // `Mth.clamp`.
                    (Some(min), Some(max)) => {
                        if value < min {
                            min
                        } else {
                            value.min(max)
                        }
                    }
                };
            }
            FuncKind::CopyState { properties } => {
                if let Some(state) = self.ctx.block_state {
                    copy_state(stack, state, properties);
                }
            }
            FuncKind::Discard => *stack = ItemStack::EMPTY,
            FuncKind::EnchantedCountIncrease {
                enchantment,
                count,
                limit,
            } => {
                let level = self
                    .ctx
                    .entity
                    .map_or(0, |e| (e.attacker_enchantment_level)(enchantment));
                if level > 0 {
                    let extra = (level as f32 * self.float(game_data, count)).round() as i32;
                    // `ItemStack.grow` and `limitSize`.
                    stack.count = get_count(stack).saturating_add(extra);
                    if *limit > 0 && !stack.is_empty() {
                        stack.count = stack.count.min(*limit);
                    }
                }
            }
            FuncKind::FurnaceSmelt => {
                if let Some(cooked) = smelted(stack.item) {
                    stack.item = cooked;
                }
            }
            FuncKind::CopyComponents {
                source,
                include,
                exclude,
            } => self.copy_components(stack, *source, include.as_deref(), exclude),
            FuncKind::CopyName(source) => {
                let name = ids::CUSTOM_NAME;
                let value = match source {
                    CopySource::BlockEntity => match self.ctx.block_entity {
                        Some(f) => f(name),
                        None => return,
                    },
                    CopySource::Entity(target) => {
                        match (self.ctx.entity_of(*target), self.ctx.world) {
                            (Some(id), Some(world)) => world.entity_component(id, name),
                            _ => return,
                        }
                    }
                    CopySource::Tool => return,
                };
                // `set(CUSTOM_NAME, getCustomName())`: no name removes the stack's.
                match value {
                    Some(v) => stack.set_component(name, v),
                    None => {
                        if stack.component(name).is_some() {
                            stack.remove_component(name);
                        }
                    }
                }
            }
            FuncKind::CopyCustomData { source, ops } => self.copy_custom_data(stack, source, ops),
            _ => self.apply_enchant(game_data, &func.kind, stack),
        }
    }

    /// The enchanting, dye and random potion modifiers of [`Self::apply`].
    fn apply_enchant(
        &mut self,
        game_data: Option<&crate::GameData>,
        kind: &'t FuncKind,
        stack: &mut ItemStack,
    ) {
        match kind {
            FuncKind::EnchantRandomly {
                options,
                only_compatible,
                additional_cost,
            } => {
                if let Some(level) =
                    self.enchant_randomly(stack, options.as_deref(), *only_compatible)
                    && *additional_cost
                    && self.allow_additional_cost
                {
                    let bound = 5i32.wrapping_add(level.wrapping_mul(10));
                    let cost = 2i32
                        .wrapping_add(self.rng.next_int(bound.max(1)))
                        .wrapping_add(level.wrapping_mul(3));
                    set_additional_trade_cost(stack, cost);
                }
            }
            FuncKind::EnchantWithLevels {
                levels,
                options,
                additional_cost,
            } => {
                let cost = self.int(game_data, levels);
                let Some(e) = self.ctx.enchanting else {
                    return;
                };
                let candidates = self.enchantment_options(options.as_deref());
                let chosen =
                    crate::enchant::select_enchantment(e, &mut *self.rng, stack, cost, &candidates);
                // `EnchantmentHelper.enchantItem`.
                if stack.item == items::BOOK.0 {
                    *stack = ItemStack::new(items::ENCHANTED_BOOK.0, 1);
                }
                for (id, level) in chosen {
                    upgrade_enchantment(stack, id, level);
                }
                if *additional_cost && self.allow_additional_cost && !stack.is_empty() && cost > 0 {
                    set_additional_trade_cost(stack, cost);
                }
            }
            FuncKind::SetRandomDyes(count) => {
                // `SetRandomDyesFunction.run`: `Util.getRandom(DyeColor.VALUES, random)` each.
                let rolls = self.int(game_data, count);
                if rolls > 0 {
                    let mut dyes = Vec::with_capacity(usize::try_from(rolls).unwrap_or(0));
                    for _ in 0..rolls {
                        dyes.push(self.rng.next_int(16));
                    }
                    let current = stack
                        .component(ids::DYED_COLOR)
                        .and_then(|v| Reader::new(v).i32().ok());
                    let rgb = crate::recipe::apply_dyes(current, &dyes);
                    *stack = stack.with_count(1);
                    stack.set_component(ids::DYED_COLOR, Box::new(rgb.to_be_bytes()));
                }
            }
            FuncKind::SetRandomPotion(options) => {
                // `HolderSet.getRandomElement` / `Registry.getRandom`: `Util.getRandomSafe`.
                let potions: Vec<u32> = match options {
                    Some(options) => options
                        .iter()
                        .flat_map(|o| (self.ctx.holder_set)(names::registry::POTION, o))
                        .collect(),
                    None => (0..hybrid_data::registry::POTION.len())
                        .filter_map(|i| u32::try_from(i).ok())
                        .collect(),
                };
                if potions.is_empty() {
                    return;
                }
                let len = i32::try_from(potions.len()).unwrap_or(i32::MAX);
                let pick = usize::try_from(self.rng.next_int(len)).unwrap_or(0);
                if let Some(&potion) = potions.get(pick) {
                    let mut out = vec![1];
                    hybrid_protocol::codec::write_varint(
                        &mut out,
                        i32::try_from(potion).unwrap_or(0),
                    );
                    out.extend_from_slice(&[0, 0, 0]);
                    stack.set_component(ids::POTION_CONTENTS, out.into_boxed_slice());
                }
            }
            FuncKind::SetEnchantments { enchantments, add } => {
                if stack.item == items::BOOK.0 {
                    // `transmuteCopy`: count and components stay.
                    stack.item = items::ENCHANTED_BOOK.0;
                }
                let component = enchantment_component(stack);
                let mut list = crate::enchant::read(stack.component(component));
                for (name, level) in enchantments {
                    let value = self.int(game_data, level);
                    for id in (self.ctx.holder_set)(names::registry::ENCHANTMENT, name) {
                        let current = list.iter().find(|(e, _)| *e == id).map_or(0, |e| e.1);
                        let level = if *add {
                            current.wrapping_add(value)
                        } else {
                            value
                        };
                        set_enchantment(&mut list, id, level.clamp(0, 255));
                    }
                }
                stack.set_component(component, crate::enchant::write(&list));
            }
            _ => self.apply_set(game_data, kind, stack),
        }
    }

    /// The damage, name, potion, stew, instrument, amplifier and custom data modifiers of
    /// [`Self::apply`].
    fn apply_set(
        &mut self,
        game_data: Option<&crate::GameData>,
        kind: &'t FuncKind,
        stack: &mut ItemStack,
    ) {
        match kind {
            FuncKind::SetDamage { damage, add } => {
                if hybrid_item::item::is_damageable(stack) {
                    let max = hybrid_item::item::max_damage(stack);
                    {
                        let base = if *add {
                            1.0 - hybrid_item::item::damage(stack) as f32 / max as f32
                        } else {
                            0.0
                        };
                        let pct = 1.0 - (self.float(game_data, damage) + base).clamp(0.0, 1.0);
                        hybrid_item::item::set_damage(stack, (pct * max as f32).floor() as i32);
                    }
                } else {
                    log::warn!("Couldn't set damage of loot item {stack:?}");
                }
            }
            FuncKind::SetName { target, name, .. } => {
                if let Some(name) = name {
                    stack.set_component(*target, name.clone());
                }
            }
            FuncKind::SetPotion(potion) => {
                // `PotionContents.EMPTY.withPotion(potion)`: no colour, effects or name.
                let mut out = vec![1];
                hybrid_protocol::codec::write_varint(
                    &mut out,
                    i32::try_from(*potion).unwrap_or(0),
                );
                out.extend_from_slice(&[0, 0, 0]);
                stack.set_component(ids::POTION_CONTENTS, out.into_boxed_slice());
            }
            FuncKind::SetStewEffect(effects) => {
                if stack.item != items::SUSPICIOUS_STEW.0 || effects.is_empty() {
                    return;
                }
                let len = i32::try_from(effects.len()).unwrap_or(i32::MAX);
                let pick = usize::try_from(self.rng.next_int(len)).unwrap_or(0);
                let Some((effect, duration, instantaneous)) = effects.get(pick) else {
                    return;
                };
                let mut duration = self.int(game_data, duration);
                if !instantaneous {
                    duration = duration.wrapping_mul(20);
                }
                let mut list = read_stew_effects(stack.component(ids::SUSPICIOUS_STEW_EFFECTS));
                list.push((*effect, duration));
                let mut out = Vec::new();
                write_len(&mut out, list.len());
                for (effect, duration) in list {
                    hybrid_protocol::codec::write_varint(
                        &mut out,
                        i32::try_from(effect).unwrap_or(0),
                    );
                    hybrid_protocol::codec::write_varint(&mut out, duration);
                }
                stack.set_component(ids::SUSPICIOUS_STEW_EFFECTS, out.into_boxed_slice());
            }
            FuncKind::SetInstrument(options) => {
                let instruments: Vec<u32> = options
                    .iter()
                    .flat_map(|o| (self.ctx.holder_set)(names::registry::INSTRUMENT, o))
                    .collect();
                if instruments.is_empty() {
                    return;
                }
                let len = i32::try_from(instruments.len()).unwrap_or(i32::MAX);
                let pick = usize::try_from(self.rng.next_int(len)).unwrap_or(0);
                if let Some(&id) = instruments.get(pick) {
                    // A registry holder: id + 1.
                    let mut out = Vec::new();
                    hybrid_protocol::codec::write_varint(
                        &mut out,
                        i32::try_from(id).unwrap_or(-1).wrapping_add(1),
                    );
                    stack.set_component(ids::INSTRUMENT, out.into_boxed_slice());
                }
            }
            FuncKind::SetOminousBottleAmplifier(amplifier) => {
                let value = self.int(game_data, amplifier).clamp(0, 4);
                let mut out = Vec::new();
                hybrid_protocol::codec::write_varint(&mut out, value);
                stack.set_component(ids::OMINOUS_BOTTLE_AMPLIFIER, out.into_boxed_slice());
            }
            FuncKind::SetCustomData(tag) => {
                // `CustomData.update(CUSTOM_DATA, stack, t -> t.merge(tag))`.
                let Some(id) = hybrid_protocol::components_nbt::type_by_name(
                    names::data_component_type::CUSTOM_DATA,
                ) else {
                    return;
                };
                let names = &hybrid_protocol::item::InstalledRegistries;
                let mut data = match stack
                    .component(id)
                    .and_then(|w| hybrid_protocol::components_nbt::to_nbt(id, w, names).ok())
                {
                    Some(hybrid_nbt::Tag::Compound(c)) => c,
                    _ => hybrid_nbt::Compound::new(),
                };
                merge_compound(&mut data, tag);
                if let Ok(wire) = hybrid_protocol::components_nbt::from_nbt(
                    id,
                    &hybrid_nbt::Tag::Compound(data),
                    names,
                ) {
                    stack.patch_mut().set(id, wire);
                }
            }
            _ => self.apply_lore_filtered(game_data, kind, stack),
        }
    }

    /// The lore, component, filtered, exploration map and item modifiers of [`Self::apply`].
    fn apply_lore_filtered(
        &mut self,
        game_data: Option<&crate::GameData>,
        kind: &'t FuncKind,
        stack: &mut ItemStack,
    ) {
        match kind {
            FuncKind::SetLore { lore, mode, .. } => {
                let Some(id) = hybrid_protocol::components_nbt::type_by_name(
                    names::data_component_type::LORE,
                ) else {
                    return;
                };
                let names = &hybrid_protocol::item::InstalledRegistries;
                let old: Vec<hybrid_nbt::Tag> = match stack
                    .component(id)
                    .and_then(|w| hybrid_protocol::components_nbt::to_nbt(id, w, names).ok())
                {
                    Some(hybrid_nbt::Tag::List(l)) => l.0,
                    _ => Vec::new(),
                };
                // `ItemLore.MAX_LINES`.
                let Some(lines) = mode.apply(&old, lore, 256) else {
                    return;
                };
                if let Ok(wire) = hybrid_protocol::components_nbt::from_nbt(
                    id,
                    &hybrid_nbt::Tag::List(hybrid_nbt::List(lines)),
                    names,
                ) {
                    stack.patch_mut().set(id, wire);
                }
            }
            FuncKind::SetComponents(components) => {
                // `applyComponentsAndValidate`: a patch that leaves the stack invalid is undone.
                let old = stack.patch.clone();
                for (id, value) in components {
                    let Some(value) = value else {
                        stack.remove_component(*id);
                        continue;
                    };
                    match hybrid_protocol::components_nbt::from_nbt(
                        *id,
                        value,
                        &hybrid_protocol::item::InstalledRegistries,
                    ) {
                        Ok(wire) => stack.set_component(*id, wire),
                        Err(e) => log::debug!("set_components: component {id}: {e}"),
                    }
                }
                // `validateStrict` (without the container and bundle contents checks).
                let max_stack = hybrid_item::item::max_stack_size(stack);
                if stack.count > max_stack
                    || (hybrid_item::item::max_damage(stack) > 0 && max_stack > 1)
                {
                    log::debug!("set_components: invalid stack, patch not applied");
                    stack.patch = old;
                }
            }
            FuncKind::Filtered {
                filter,
                full,
                on_pass,
                on_fail,
            } => {
                let pass = {
                    let level = |name: &str| self.stack_enchantment_level(stack, name);
                    filter
                        .as_ref()
                        .is_some_and(|p| self.item_matches(p, stack, &level))
                        || full
                            .as_ref()
                            .zip(self.ctx.world)
                            .is_some_and(|(p, w)| w.item_matches(p, stack))
                };
                let next = if pass { on_pass } else { on_fail };
                if let Some(f) = next {
                    self.apply(game_data, f, stack);
                }
            }
            FuncKind::ExplorationMap(request) => {
                // `ExplorationMapFunction.run`: any stack (the explorer map items of 26.3) gets
                // new map data to the structure (`applyNewSavedData`: its type is kept).
                if stack.is_empty() {
                    return;
                }
                if let (Some(origin), Some(explore)) = (self.ctx.origin, self.ctx.exploration_map)
                    && let Some(map) = explore(request, origin)
                {
                    // `applyNewSavedData` + `addTargetDecoration` on the stack itself.
                    hybrid_item::components::take_exploration_map(stack, &map);
                }
            }
            FuncKind::SetItem(item) => {
                if !stack.is_empty() {
                    stack.item = *item;
                }
            }
            _ => self.apply_contents(game_data, kind, stack),
        }
    }

    /// The attribute, container contents, loot table, player head and component edit
    /// modifiers of [`Self::apply`].
    fn apply_contents(
        &mut self,
        game_data: Option<&crate::GameData>,
        kind: &'t FuncKind,
        stack: &mut ItemStack,
    ) {
        match kind {
            FuncKind::SetAttributes { modifiers, replace } => {
                let name = names::data_component_type::ATTRIBUTE_MODIFIERS;
                let Some(id) = hybrid_protocol::components_nbt::type_by_name(name) else {
                    return;
                };
                let mut entries = if *replace {
                    Vec::new()
                } else {
                    match component_nbt(stack, id) {
                        Some(hybrid_nbt::Tag::List(l)) => l.0,
                        _ => Vec::new(),
                    }
                };
                for m in modifiers {
                    // `Util.getRandom(slots, random)`, then the amount.
                    let len = i32::try_from(m.slots.len()).unwrap_or(i32::MAX);
                    let slot = usize::try_from(self.rng.next_int(len)).unwrap_or(0);
                    let amount = self.float(game_data, &m.amount);
                    entries.retain(|e| {
                        let field = |k: &str| {
                            e.as_compound()
                                .and_then(|c| c.get(k))
                                .and_then(hybrid_nbt::Tag::as_str)
                                .map(qualify)
                        };
                        !(field("type").as_deref() == Some(&*m.attribute)
                            && field("id").as_deref() == Some(&*m.id))
                    });
                    entries.push(hybrid_nbt::Tag::Compound(
                        hybrid_nbt::Compound::new()
                            .with("type", &*m.attribute)
                            .with("id", &*m.id)
                            .with("amount", f64::from(amount))
                            .with("operation", &*m.operation)
                            .with("slot", m.slots.get(slot).map_or("any", |s| &**s)),
                    ));
                }
                set_component_nbt(
                    stack,
                    id,
                    &hybrid_nbt::Tag::List(hybrid_nbt::List(entries)),
                );
            }
            FuncKind::SetContents { component, entries } => {
                if stack.is_empty() {
                    return;
                }
                // `entry.expand(context, e -> e.createItemStack(splitter, context))` of each
                // entry, without the pending modifiers of the stack itself.
                let saved = std::mem::take(&mut self.post);
                let keep = std::mem::replace(&mut self.keep_empty, false);
                let mark = self.out.len();
                for entry in entries {
                    let mut chain = Vec::new();
                    let mut candidates = Vec::new();
                    self.expand(game_data, entry, &mut chain, &mut candidates);
                    for c in &candidates {
                        self.create(game_data, c);
                    }
                }
                let contents: Vec<ItemStack> = self.out.drain(mark..).collect();
                self.post = saved;
                self.keep_empty = keep;
                if !self.failed && set_container_contents(stack, *component, contents).is_err() {
                    self.failed = true;
                }
            }
            FuncKind::ModifyContents {
                component,
                modifier,
            } => {
                if stack.is_empty() {
                    return;
                }
                let Some(mut contents) = container_contents(stack, *component) else {
                    return;
                };
                for item in &mut contents {
                    if item.is_empty() {
                        continue;
                    }
                    self.apply(game_data, modifier, item);
                    if self.failed {
                        return;
                    }
                    // `limitSize(getMaxStackSize())`.
                    let max = hybrid_item::item::max_stack_size(item);
                    if item.count > max {
                        item.count = max;
                    }
                }
                if set_container_contents(stack, *component, contents).is_err() {
                    self.failed = true;
                }
            }
            FuncKind::SetLootTable(value) => {
                if !stack.is_empty() {
                    set_component_nbt(stack, ids::CONTAINER_LOOT, value);
                }
            }
            FuncKind::FillPlayerHead(target) => {
                if stack.item != items::PLAYER_HEAD.0 {
                    return;
                }
                let entity = self.ctx.entity_of(*target);
                if let Some(profile) = entity.zip(self.ctx.world).and_then(|(e, w)| w.profile(e)) {
                    set_component_nbt(stack, ids::PROFILE, &profile);
                }
            }
            FuncKind::Edit {
                component,
                default,
                edit,
            } => self.edit_component(game_data, stack, *component, default, edit),
            // `Noop`; the other kinds are applied by the earlier groups.
            FuncKind::Ref(_) | FuncKind::Sequence(_) | FuncKind::SetCount { .. } => {}
            FuncKind::ApplyBonus { .. } | FuncKind::ExplosionDecay => {}
            FuncKind::LimitCount { .. } | FuncKind::CopyState { .. } | FuncKind::Discard => {}
            FuncKind::EnchantedCountIncrease { .. } | FuncKind::FurnaceSmelt => {}
            FuncKind::CopyComponents { .. } | FuncKind::CopyName(_) => {}
            FuncKind::CopyCustomData { .. } | FuncKind::EnchantRandomly { .. } => {}
            FuncKind::EnchantWithLevels { .. } | FuncKind::SetRandomDyes(_) => {}
            FuncKind::SetRandomPotion(_) | FuncKind::SetEnchantments { .. } => {}
            FuncKind::SetDamage { .. } | FuncKind::SetName { .. } | FuncKind::SetPotion(_) => {}
            FuncKind::SetStewEffect(_) | FuncKind::SetInstrument(_) => {}
            FuncKind::ExplorationMap(_) | FuncKind::SetOminousBottleAmplifier(_) => {}
            FuncKind::SetComponents(_) | FuncKind::SetCustomData(_) => {}
            FuncKind::SetLore { .. } | FuncKind::SetItem(_) | FuncKind::Filtered { .. } => {}
            FuncKind::Noop => {}
        }
    }

    /// `CopyComponentsFunction.run`.
    fn copy_components(
        &self,
        stack: &mut ItemStack,
        source: CopySource,
        include: Option<&[u16]>,
        exclude: &[u16],
    ) {
        let get: Box<dyn Fn(u16) -> Option<Box<[u8]>> + '_> = match source {
            CopySource::BlockEntity => match self.ctx.block_entity {
                Some(f) => Box::new(f),
                None => return,
            },
            CopySource::Tool => match self.ctx.tool {
                Some(tool) => Box::new(|t| {
                    hybrid_item::item_nbt::effective_component(tool, t)
                        .map(|c| c.into_owned().into_boxed_slice())
                }),
                None => return,
            },
            CopySource::Entity(target) => match (self.ctx.entity_of(target), self.ctx.world) {
                (Some(id), Some(world)) => Box::new(move |t| world.entity_component(id, t)),
                _ => return,
            },
        };
        let types: Box<dyn Iterator<Item = u16>> = match include {
            Some(list) => Box::new(list.iter().copied()),
            None => Box::new(all_component_types()),
        };
        for t in types {
            if !exclude.contains(&t)
                && let Some(value) = get(t)
            {
                stack.set_component(t, value);
            }
        }
    }

    /// `CopyCustomDataFunction.run`: the operations on a copy of the stack's custom data,
    /// written back if any changed it (`CustomData.set`: an empty tag removes it).
    fn copy_custom_data(&self, stack: &mut ItemStack, source: &NbtSource, ops: &[CopyOp]) {
        let Some(world) = self.ctx.world else {
            return;
        };
        let tag = match source {
            NbtSource::Entity(target) => self
                .ctx
                .entity_of(*target)
                .and_then(|id| world.entity_nbt(id)),
            NbtSource::BlockEntity => self.ctx.block_entity_nbt.and_then(|f| f()),
            // `CommandStorage.get`: an unknown storage is an empty compound.
            NbtSource::Storage(id) => Some(world.storage(id).unwrap_or_default()),
        };
        let Some(tag) = tag.map(hybrid_nbt::Tag::Compound) else {
            return;
        };
        let Some(cid) = hybrid_protocol::components_nbt::type_by_name(
            names::data_component_type::CUSTOM_DATA,
        ) else {
            return;
        };
        let mut target: Option<hybrid_nbt::Tag> = None;
        for op in ops {
            let found = world.nbt_get(&op.source, &tag);
            if found.is_empty() {
                continue;
            }
            let target = target.get_or_insert_with(|| match component_nbt(stack, cid) {
                Some(t @ hybrid_nbt::Tag::Compound(_)) => t,
                _ => hybrid_nbt::Tag::Compound(hybrid_nbt::Compound::new()),
            });
            world.nbt_merge(&op.target, op.op, &found, target);
        }
        match target {
            Some(hybrid_nbt::Tag::Compound(c)) if c.is_empty() => {
                if stack.component(cid).is_some() {
                    stack.remove_component(cid);
                }
            }
            Some(t) => set_component_nbt(stack, cid, &t),
            None => {}
        }
    }

    /// [`FuncKind::Edit`]: `ItemStack.update(component, default, edit)`.
    fn edit_component(
        &mut self,
        data: Option<&crate::GameData>,
        stack: &mut ItemStack,
        component: u16,
        default: &hybrid_nbt::Tag,
        edit: &'t ComponentEdit,
    ) {
        use hybrid_nbt::{Compound, List, Tag};
        let mut value = component_nbt(stack, component).unwrap_or_else(|| default.clone());
        let list_of = |c: &Compound, key: &str| -> Vec<Tag> {
            match c.get(key) {
                Some(Tag::List(l)) => l.0.clone(),
                Some(Tag::IntArray(a)) => a.iter().map(|&v| Tag::Int(v)).collect(),
                _ => Vec::new(),
            }
        };
        match edit {
            ComponentEdit::Fields(fields) => {
                let Tag::Compound(c) = &mut value else {
                    return;
                };
                for (k, v) in fields.iter() {
                    c.insert(k, v.clone());
                }
            }
            ComponentEdit::List {
                key,
                values,
                op,
                max,
                fields,
            } => {
                let Tag::Compound(c) = &mut value else {
                    return;
                };
                let old = list_of(c, key);
                let new = op.apply(&old, values, *max).unwrap_or(old);
                c.insert(*key, List(new));
                for (k, v) in fields.iter() {
                    c.insert(k, v.clone());
                }
            }
            ComponentEdit::Layers { patterns, append } => {
                let mut layers = match (&value, append) {
                    (Tag::List(l), true) => l.0.clone(),
                    _ => Vec::new(),
                };
                layers.extend(patterns.iter().cloned());
                value = Tag::List(List(layers));
            }
            ComponentEdit::Tooltips(toggles) => {
                let Tag::Compound(c) = &mut value else {
                    return;
                };
                let mut hidden: Vec<String> = list_of(c, "hidden_components")
                    .iter()
                    .filter_map(Tag::as_str)
                    .map(|h| qualify(h).into_owned())
                    .collect();
                for (name, shown) in toggles {
                    let at = hidden.iter().position(|h| h == &**name);
                    match (at, shown) {
                        (None, false) => hidden.push(name.to_string()),
                        (Some(i), true) => {
                            hidden.remove(i);
                        }
                        _ => {}
                    }
                }
                c.insert(
                    "hidden_components",
                    List(hidden.into_iter().map(Tag::String).collect()),
                );
            }
            ComponentEdit::ModelData {
                floats,
                flags,
                strings,
                colors,
            } => {
                let Tag::Compound(c) = &mut value else {
                    return;
                };
                if let Some((values, op)) = floats {
                    let new: Vec<Tag> = values
                        .iter()
                        .map(|f| Tag::Float(self.float(data, f)))
                        .collect();
                    let old = list_of(c, "floats");
                    c.insert(
                        "floats",
                        List(op.apply(&old, &new, usize::MAX).unwrap_or(old)),
                    );
                }
                for (key, section) in [("flags", flags), ("strings", strings)] {
                    if let Some((values, op)) = section {
                        let old = list_of(c, key);
                        c.insert(key, List(op.apply(&old, values, usize::MAX).unwrap_or(old)));
                    }
                }
                if let Some((values, op)) = colors {
                    let new: Vec<Tag> =
                        values.iter().map(|v| Tag::Int(self.int(data, v))).collect();
                    let old = list_of(c, "colors");
                    let all = op.apply(&old, &new, usize::MAX).unwrap_or(old);
                    let ints: Vec<i32> = all
                        .iter()
                        .filter_map(|t| match t {
                            Tag::Int(v) => Some(*v),
                            _ => None,
                        })
                        .collect();
                    c.insert("colors", Tag::IntArray(ints));
                }
            }
        }
        set_component_nbt(stack, component, &value);
    }

    /// `EnchantRandomlyFunction.run`.
    fn enchant_randomly(
        &mut self,
        stack: &mut ItemStack,
        options: Option<&[Box<str>]>,
        only_compatible: bool,
    ) -> Option<i32> {
        let e = self.ctx.enchanting?;
        let is_book = stack.item == items::BOOK.0;
        let check = !is_book && only_compatible;
        let candidates: Vec<u32> = self
            .enchantment_options(options)
            .into_iter()
            .filter(|&id| !check || e.can_enchant(id, stack))
            .collect();
        if candidates.is_empty() {
            log::warn!("Couldn't find a compatible enchantment for {stack:?}");
            return None;
        }
        let len = i32::try_from(candidates.len()).unwrap_or(i32::MAX);
        let pick = usize::try_from(self.rng.next_int(len)).unwrap_or(0);
        let &id = candidates.get(pick)?;
        let max = e.get(id).map_or(1, |info| info.max_level);
        let level = next_int_between(&mut *self.rng, 1, max);
        if is_book {
            *stack = ItemStack::new(items::ENCHANTED_BOOK.0, 1);
        }
        upgrade_enchantment(stack, id, level);
        Some(level)
    }

    /// `ApplyBonusCount.Formula.calculateNewCount`.
    fn bonus(&mut self, formula: &Formula, count: i32, level: i32) -> i32 {
        match formula {
            Formula::OreDrops => {
                if level > 0 {
                    let bound = level.saturating_add(2);
                    let bonus = (self.rng.next_int(bound) - 1).max(0);
                    count.wrapping_mul(bonus + 1)
                } else {
                    count
                }
            }
            Formula::UniformBonusCount { multiplier } => {
                let bound = multiplier.wrapping_mul(level).wrapping_add(1);
                if bound > 0 {
                    count.wrapping_add(self.rng.next_int(bound))
                } else {
                    count
                }
            }
            Formula::BinomialWithBonusCount { extra, probability } => {
                let mut count = count;
                for _ in 0..level.saturating_add(*extra) {
                    if self.rng.next_float() < *probability {
                        count = count.wrapping_add(1);
                    }
                }
                count
            }
        }
    }
}

/// `ItemStack.getCount`: 0 for an empty stack, whose count can be below 0 after `set_count`
/// (a later `grow` starts from 0).
fn get_count(stack: &ItemStack) -> i32 {
    if stack.is_empty() { 0 } else { stack.count }
}
