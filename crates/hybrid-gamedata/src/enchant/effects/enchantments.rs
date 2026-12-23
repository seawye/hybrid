//! The loaded enchantments and the queries over their effect components.

use super::{
    ChargingSounds, Conditional, EnchantContext, Enchantment, Enchantments, EntityEffect,
    FloatRandom, Party, Requirement, ValueEffect, WorldAnswers,
};
use hybrid_item::item::{EquipmentSlot, ItemStack};

impl Enchantments {
    pub fn new(mut list: Vec<Enchantment>) -> Self {
        let mut player_reads_world = false;
        for e in &mut list {
            let protection = e.damage_protection.iter().map(|c| &c.requirements);
            let immunity = e.damage_immunity.iter().map(|c| &c.requirements);
            let defence: Vec<&Requirement> = protection.chain(immunity).flatten().collect();
            let reads_attacker = defence.iter().any(|r| r.reads_attacker());
            let reads_world = defence.iter().any(|r| r.reads_world());
            let located = e.tick.iter().chain(&e.location_changed);
            player_reads_world |= reads_world
                || located
                    .filter_map(|c| c.requirements.as_ref())
                    .any(Requirement::reads_world);
            e.defence_reads_attacker = reads_attacker;
            e.defence_reads_world = reads_world;
        }
        Enchantments {
            defence_reads_attacker: list.iter().any(|e| e.defence_reads_attacker),
            player_reads_world,
            list,
        }
    }

    /// The answers of the entities of `cx` for the `armor_effectiveness` effects of `weapon`,
    /// for [`Self::modify_armor_effectiveness`] once the entities are lent out.
    pub fn armor_effectiveness_answers<'a>(
        &'a self,
        weapon: &ItemStack,
        cx: &EnchantContext<'_>,
    ) -> WorldAnswers<'a> {
        let mut tests = Vec::new();
        for (e, _) in self.of(weapon) {
            for r in e
                .armor_effectiveness
                .iter()
                .filter_map(|c| c.requirements.as_ref())
            {
                r.world_tests(&mut tests);
            }
        }
        let answer = |(target, p)| {
            let id = cx.entity_of(target)?;
            Some((id, p, cx.entity_matches(target, p)))
        };
        WorldAnswers(tests.into_iter().filter_map(answer).collect())
    }

    /// The enchantments of `stack` with their definitions.
    #[inline]
    pub fn of<'a>(
        &'a self,
        stack: &ItemStack,
    ) -> impl Iterator<Item = (&'a Enchantment, i32)> + use<'a> {
        hybrid_item::item::enchantments(stack)
            .into_iter()
            .filter(|&(_, level)| level > 0)
            .filter_map(|(id, level)| Some((self.list.get(usize::try_from(id).ok()?)?, level)))
    }

    fn run(
        &self,
        game_data: Option<&crate::GameData>,
        stack: &ItemStack,
        pick: impl Fn(&Enchantment) -> &[Conditional<ValueEffect>],
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
        value: f32,
    ) -> f32 {
        let mut value = value;
        for (e, level) in self.of(stack) {
            for c in pick(e) {
                if c.requirements
                    .as_ref()
                    .is_none_or(|r| r.test(game_data, cx, level, random))
                {
                    value = c.effect.process(level, random, value);
                }
            }
        }
        value
    }

    /// The value effects of `stack` in an item context (`itemContext(level, enchantmentLevel,
    /// tool)`): requirements see only `tool`.
    fn run_item(
        &self,
        game_data: Option<&crate::GameData>,
        stack: &ItemStack,
        pick: impl Fn(&Enchantment) -> &[Conditional<ValueEffect>],
        tool: Option<&ItemStack>,
        random: &mut dyn FloatRandom,
        value: f32,
    ) -> f32 {
        let mut value = value;
        // `itemContext(level, enchantmentLevel, stack)`: the tool is the item itself unless
        // the effect names another one (the ammo).
        let tool = tool.or(Some(stack));
        for (e, level) in self.of(stack) {
            for c in pick(e) {
                if c.requirements
                    .as_ref()
                    .is_none_or(|r| r.test_item(game_data, tool, level, random))
                {
                    value = c.effect.process(level, random, value);
                }
            }
        }
        value
    }

    /// `EnchantmentHelper.modifyCrossbowChargingTime`: at least 0.
    pub fn crossbow_charge_time(
        &self,
        crossbow: &ItemStack,
        random: &mut dyn FloatRandom,
        time: f32,
    ) -> f32 {
        let mut time = time;
        for (e, level) in self.of(crossbow) {
            if let Some(effect) = &e.crossbow_charge_time {
                time = effect.process(level, random, time);
            }
        }
        time.max(0.0)
    }

    /// `EnchantmentHelper.getTridentSpinAttackStrength`: 0 without Riptide.
    pub fn trident_spin_attack_strength(
        &self,
        stack: &ItemStack,
        random: &mut dyn FloatRandom,
    ) -> f32 {
        let mut v = 0.0;
        for (e, level) in self.of(stack) {
            if let Some(effect) = &e.trident_spin_attack_strength {
                v = effect.process(level, random, v);
            }
        }
        v
    }

    /// `pickHighestLevel(TRIDENT_SOUND)`: the sound of the highest level, if any.
    pub fn trident_sound(&self, stack: &ItemStack) -> Option<&str> {
        let mut found: Option<(&Enchantment, i32)> = None;
        for (e, level) in self.of(stack) {
            if !e.trident_sound.is_empty() && found.is_none_or(|(_, l)| level > l) {
                found = Some((e, level));
            }
        }
        let (e, level) = found?;
        let i = usize::try_from(level)
            .unwrap_or(1)
            .min(e.trident_sound.len())
            .saturating_sub(1);
        e.trident_sound.get(i).map(String::as_str)
    }

    /// `EnchantmentHelper.getTridentReturnToOwnerAcceleration` (Loyalty), the requirements in
    /// an entity context without one (`None` holds only requirement-free effects).
    pub fn trident_return_acceleration(
        &self,
        game_data: Option<&crate::GameData>,
        stack: &ItemStack,
        random: &mut dyn FloatRandom,
    ) -> i32 {
        self.run_item(
            game_data,
            stack,
            |e| &e.trident_return_acceleration,
            None,
            random,
            0.0,
        ) as i32
    }

    /// `EnchantmentHelper.getFishingTimeReduction` (Lure), in seconds.
    pub fn fishing_time_reduction(
        &self,
        game_data: Option<&crate::GameData>,
        rod: &ItemStack,
        random: &mut dyn FloatRandom,
    ) -> f32 {
        self.run_item(
            game_data,
            rod,
            |e| &e.fishing_time_reduction,
            None,
            random,
            0.0,
        )
        .max(0.0)
    }

    /// `EnchantmentHelper.getFishingLuckBonus` (Luck of the Sea).
    #[inline]
    pub fn fishing_luck_bonus(
        &self,
        game_data: Option<&crate::GameData>,
        rod: &ItemStack,
        random: &mut dyn FloatRandom,
    ) -> i32 {
        let v = self.run_item(game_data, rod, |e| &e.fishing_luck_bonus, None, random, 0.0) as i32;
        v.max(0)
    }

    /// `EnchantmentHelper.onHitBlock`: the `hit_block` effects whose requirements hold, with
    /// their level.
    pub fn hit_block_effects(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
    ) -> Vec<(EntityEffect, i32)> {
        let mut out = Vec::new();
        for (e, level) in self.of(weapon) {
            for c in &e.hit_block {
                if c.requirements
                    .as_ref()
                    .is_none_or(|r| r.test(game_data, cx, level, random))
                {
                    out.push((c.effect.clone(), level));
                }
            }
        }
        out
    }

    /// `EnchantmentHelper.doPostPiercingAttackEffects`: the `post_piercing_attack` effects of
    /// the main hand `weapon` whose requirements hold (the user is `this`), with their level.
    pub fn post_piercing_attack_effects(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
    ) -> Vec<(EntityEffect, i32)> {
        let mut out = Vec::new();
        for (e, level) in self.of(weapon) {
            if !e.works_in(EquipmentSlot::MainHand) {
                continue;
            }
            for c in &e.post_piercing_attack {
                if c.requirements
                    .as_ref()
                    .is_none_or(|r| r.test(game_data, cx, level, random))
                {
                    out.push((c.effect.clone(), level));
                }
            }
        }
        out
    }

    /// `EnchantmentHelper.pickHighestLevel(CROSSBOW_CHARGING_SOUNDS)`: the entry for the
    /// level of the highest enchantment that has the effect.
    pub fn crossbow_charging_sounds(&self, crossbow: &ItemStack) -> Option<&ChargingSounds> {
        let mut found: Option<(&Enchantment, i32)> = None;
        for (e, level) in self.of(crossbow) {
            if !e.crossbow_charging_sounds.is_empty() && found.is_none_or(|(_, l)| level > l) {
                found = Some((e, level));
            }
        }
        let (e, level) = found?;
        let i = usize::try_from(level)
            .unwrap_or(1)
            .min(e.crossbow_charging_sounds.len())
            .saturating_sub(1);
        e.crossbow_charging_sounds.get(i)
    }

    /// `EnchantmentHelper.processProjectileCount`: at least 0 (the entity requirements of the
    /// shooter are not evaluated; Vanilla's data has none).
    pub fn projectile_count(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        random: &mut dyn FloatRandom,
        count: i32,
    ) -> i32 {
        let v = self.run_item(
            game_data,
            weapon,
            |e| &e.projectile_count,
            None,
            random,
            count as f32,
        ) as i32;
        v.max(0)
    }

    /// `EnchantmentHelper.processBlockExperience` (`MutableFloat.intValue`).
    pub fn block_experience(
        &self,
        game_data: Option<&crate::GameData>,
        tool: &ItemStack,
        random: &mut dyn FloatRandom,
        amount: i32,
    ) -> i32 {
        self.run_item(
            game_data,
            tool,
            |e| &e.block_experience,
            None,
            random,
            amount as f32,
        ) as i32
    }

    /// Whether any enchantment has a `mob_experience` effect (skips the killer's equipment
    /// walk when none does).
    #[inline]
    pub fn has_mob_experience(&self) -> bool {
        self.list.iter().any(|e| !e.mob_experience.is_empty())
    }

    /// `EnchantmentHelper.processMobExperience`: the killer's equipment, in the slots its
    /// enchantments work in, changes the experience of a killed mob (`cx.this` is the killed
    /// mob, `random` its random; `MutableFloat.intValue`).
    pub fn mob_experience(
        &self,
        game_data: Option<&crate::GameData>,
        equipment: &[(EquipmentSlot, &ItemStack)],
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
        amount: i32,
    ) -> i32 {
        let mut value = amount as f32;
        for &(slot, stack) in equipment {
            for (e, level) in self.of(stack) {
                if !e.works_in(slot) {
                    continue;
                }
                for c in &e.mob_experience {
                    if c.requirements
                        .as_ref()
                        .is_none_or(|r| r.test(game_data, cx, level, random))
                    {
                        value = c.effect.process(level, random, value);
                    }
                }
            }
        }

        value as i32
    }

    /// Whether any enchantment has an `equipment_drops` effect.
    #[inline]
    pub fn has_equipment_drops(&self) -> bool {
        self.list.iter().any(|e| !e.equipment_drops.is_empty())
    }

    /// `EnchantmentHelper.processEquipmentDropChance` as `Mob.dropCustomDeathLoot` calls it:
    /// the living killer's equipment (in the slots its enchantments work in) changes the drop
    /// chance of one slot. Vanilla passes the killer as the entity, so `cx` is the damage
    /// context with the killer as `this`, `random` the killer's random, and the effects run
    /// twice: first those with `enchanted` `victim`, then those with `enchanted` `attacker`.
    pub fn equipment_drop_chance(
        &self,
        game_data: Option<&crate::GameData>,
        equipment: &[(EquipmentSlot, &ItemStack)],
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
        chance: f32,
    ) -> f32 {
        let mut value = chance;
        for enchanted in [Party::Victim, Party::Attacker] {
            for &(slot, stack) in equipment {
                for (e, level) in self.of(stack) {
                    if !e.works_in(slot) {
                        continue;
                    }
                    for d in &e.equipment_drops {
                        if d.enchanted == enchanted
                            && d.requirements
                                .as_ref()
                                .is_none_or(|r| r.test(game_data, cx, level, random))
                        {
                            value = d.effect.process(level, random, value);
                        }
                    }
                }
            }
        }
        value
    }

    /// `EnchantmentHelper.processProjectileSpread`: at least 0.
    pub fn projectile_spread(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        random: &mut dyn FloatRandom,
        angle: f32,
    ) -> f32 {
        self.run_item(
            game_data,
            weapon,
            |e| &e.projectile_spread,
            None,
            random,
            angle,
        )
        .max(0.0)
    }

    /// `EnchantmentHelper.getPiercingCount(weapon, ammo)`: at least 0.
    pub fn piercing_count(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        ammo: &ItemStack,
        random: &mut dyn FloatRandom,
    ) -> i32 {
        let v = self.run_item(
            game_data,
            weapon,
            |e| &e.projectile_piercing,
            Some(ammo),
            random,
            0.0,
        ) as i32;
        v.max(0)
    }

    /// `EnchantmentHelper.processDurabilityChange(stack, amount)` (`MutableFloat.intValue`):
    /// the `item_damage` effects in the item's context (the stack is the tool).
    pub fn durability_change(
        &self,
        game_data: Option<&crate::GameData>,
        stack: &ItemStack,
        random: &mut dyn FloatRandom,
        amount: i32,
    ) -> i32 {
        self.run_item(
            game_data,
            stack,
            |e| &e.item_damage,
            Some(stack),
            random,
            amount as f32,
        ) as i32
    }

    /// `EnchantmentHelper.processAmmoUse(weapon, ammo, amount)`.
    pub fn ammo_use(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        ammo: &ItemStack,
        random: &mut dyn FloatRandom,
        amount: i32,
    ) -> i32 {
        self.run_item(
            game_data,
            weapon,
            |e| &e.ammo_use,
            Some(ammo),
            random,
            amount as f32,
        ) as i32
    }

    /// `EnchantmentHelper.modifyDamage`.
    #[inline]
    pub fn modify_damage(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
        damage: f32,
    ) -> f32 {
        self.run(game_data, weapon, |e| &e.damage, cx, random, damage)
    }

    /// `EnchantmentHelper.modifyKnockback`.
    #[inline]
    pub fn modify_knockback(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
        knockback: f32,
    ) -> f32 {
        self.run(game_data, weapon, |e| &e.knockback, cx, random, knockback)
    }

    /// `EnchantmentHelper.modifyArmorEffectiveness`.
    pub fn modify_armor_effectiveness(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
        value: f32,
    ) -> f32 {
        self.run(
            game_data,
            weapon,
            |e| &e.armor_effectiveness,
            cx,
            random,
            value,
        )
    }

    /// `EnchantmentHelper.modifyFallBasedDamage` (mace smash attacks).
    pub fn modify_fall_based_damage(
        &self,
        game_data: Option<&crate::GameData>,
        weapon: &ItemStack,
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
        value: f32,
    ) -> f32 {
        self.run(
            game_data,
            weapon,
            |e| &e.smash_damage_per_fallen_block,
            cx,
            random,
            value,
        )
    }

    /// `EnchantmentHelper.getDamageProtection`: the protection of the equipment in the slots
    /// its enchantments work in.
    pub fn damage_protection(
        &self,
        game_data: Option<&crate::GameData>,
        equipment: &[(EquipmentSlot, &ItemStack)],
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
    ) -> f32 {
        let mut value = 0.0;
        for &(slot, stack) in equipment {
            for (e, level) in self.of(stack) {
                if !e.works_in(slot) {
                    continue;
                }
                for c in &e.damage_protection {
                    if c.requirements
                        .as_ref()
                        .is_none_or(|r| r.test(game_data, cx, level, random))
                    {
                        value = c.effect.process(level, random, value);
                    }
                }
            }
        }
        value
    }

    /// `EnchantmentHelper.isImmuneToDamage`: an enchantment of the equipment, in a slot it
    /// works in, has a `damage_immunity` effect whose requirements hold.
    pub fn immune_to_damage(
        &self,
        game_data: Option<&crate::GameData>,
        equipment: &[(EquipmentSlot, &ItemStack)],
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
    ) -> bool {
        for &(slot, stack) in equipment {
            for (e, level) in self.of(stack) {
                if !e.works_in(slot) {
                    continue;
                }
                for c in &e.damage_immunity {
                    if c.requirements
                        .as_ref()
                        .is_none_or(|r| r.test(game_data, cx, level, random))
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// `Enchantment.doPostAttack` of every enchantment of `stack` for `party`: the post
    /// attack effects whose requirements hold, with their enchantment level and who they
    /// affect, in order.
    pub fn post_attack_effects(
        &self,
        game_data: Option<&crate::GameData>,
        stack: &ItemStack,
        slot: Option<EquipmentSlot>,
        party: Party,
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
    ) -> Vec<(EntityEffect, i32, Party)> {
        let mut out = Vec::new();
        for (e, level) in self.of(stack) {
            if slot.is_some_and(|s| !e.works_in(s)) {
                continue;
            }
            for p in &e.post_attack {
                if p.enchanted == party
                    && p.requirements
                        .as_ref()
                        .is_none_or(|r| r.test(game_data, cx, level, random))
                {
                    out.push((p.effect.clone(), level, p.affected));
                }
            }
        }
        out
    }

    /// `Enchantment.onProjectileSpawned` of every enchantment of `weapon`: the
    /// `projectile_spawned` effects whose requirements hold (the projectile is `this`), with
    /// their level.
    ///
    /// Unconditional `ignite` effects are left out: they applied when the projectile was made.
    pub fn projectile_spawned_effects(
        &self,
        data: Option<&crate::GameData>,
        weapon: &ItemStack,
        cx: &EnchantContext<'_>,
        random: &mut dyn FloatRandom,
    ) -> Vec<(EntityEffect, i32)> {
        let mut out = Vec::new();
        for (e, level) in self.of(weapon) {
            for c in &e.projectile_spawned {
                let early = c.requirements.is_none() && matches!(c.effect, EntityEffect::Ignite(_));
                if !early
                    && c.requirements
                        .as_ref()
                        .is_none_or(|r| r.test(data, cx, level, random))
                {
                    out.push((c.effect.clone(), level));
                }
            }
        }
        out
    }

    /// Whether any enchantment of `stack` has `tick` or `location_changed` effects.
    #[inline]
    pub fn has_location_effects(&self, stack: &ItemStack) -> bool {
        !stack.is_empty()
            && self
                .of(stack)
                .any(|(e, _)| !e.tick.is_empty() || !e.location_changed.is_empty())
    }

    /// Whether `onProjectileSpawned` of `stack` has more than unconditional `ignite` effects
    /// (those apply at once through [`Enchantments::projectile_ignite`]).
    pub fn has_general_projectile_spawned(&self, stack: &ItemStack) -> bool {
        !stack.is_empty()
            && self.of(stack).any(|(e, _)| {
                e.projectile_spawned.iter().any(|c| {
                    c.requirements.is_some() || !matches!(c.effect, EntityEffect::Ignite(_))
                })
            })
    }

    /// The seconds `onProjectileSpawned` sets a shot projectile on fire for (Flame).
    pub fn projectile_ignite(&self, weapon: &ItemStack) -> Option<f32> {
        self.of(weapon)
            .flat_map(|(e, level)| {
                e.projectile_spawned
                    .iter()
                    .filter(|c| c.requirements.is_none())
                    .filter_map(move |c| c.effect.ignite_seconds(level))
            })
            .reduce(f32::max)
    }

    /// [`Self::attribute_modifiers`] with the modifiers' ids (`idForSlot`: the effect's id
    /// and `/` and the slot's name).
    pub fn attribute_modifier_ids(
        &self,
        stack: &ItemStack,
        slot: EquipmentSlot,
        attribute: &str,
        out: &mut Vec<(String, u8, f64)>,
    ) {
        for (e, level) in self.of(stack) {
            if !e.works_in(slot) {
                continue;
            }
            for a in &e.attributes {
                if a.attribute == attribute {
                    let id = format!("{}/{}", a.id, slot_name(slot));
                    out.push((id, a.operation, f64::from(a.amount.calculate(level))));
                }
            }
        }
    }

    /// The `minecraft:attributes` modifiers of a stack's enchantments for `attribute` in
    /// `slot`: `(operation, amount)`.
    pub fn attribute_modifiers(
        &self,
        stack: &ItemStack,
        slot: EquipmentSlot,
        attribute: &str,
        out: &mut Vec<(u8, f64)>,
    ) {
        for (e, level) in self.of(stack) {
            if !e.works_in(slot) {
                continue;
            }
            for a in &e.attributes {
                if a.attribute == attribute {
                    out.push((a.operation, f64::from(a.amount.calculate(level))));
                }
            }
        }
    }
}

/// `EquipmentSlot.getSerializedName`.
pub fn slot_name(slot: EquipmentSlot) -> &'static str {
    match slot {
        EquipmentSlot::MainHand => "mainhand",
        EquipmentSlot::OffHand => "offhand",
        EquipmentSlot::Feet => "feet",
        EquipmentSlot::Legs => "legs",
        EquipmentSlot::Chest => "chest",
        EquipmentSlot::Head => "head",
        EquipmentSlot::Body => "body",
        EquipmentSlot::Saddle => "saddle",
    }
}
