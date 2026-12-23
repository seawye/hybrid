//! Enchantment effects in combat (Vanilla `Enchantment` effect components and
//! `EnchantmentHelper`), read from the `minecraft:enchantment` entries of the data packs, so
//! data packs change and add them: `minecraft:damage`, `minecraft:knockback`,
//! `minecraft:damage_protection`, `minecraft:armor_effectiveness`,
//! `minecraft:smash_damage_per_fallen_block`, `minecraft:post_attack` (`ignite`,
//! `apply_mob_effect`, `damage_entity`, `change_item_damage`),
//! `minecraft:projectile_spawned` (`ignite`) and `minecraft:attributes`, and the ones of
//! projectile weapons: `minecraft:crossbow_charge_time`, `minecraft:crossbow_charging_sounds`,
//! `minecraft:projectile_count`, `minecraft:projectile_spread`, `minecraft:projectile_piercing`
//! and `minecraft:ammo_use`.
//!
//! Requirements are the loot conditions enchantments use ([`Requirement`]). One path evaluates
//! them: [`Requirement::test`] with an [`EnchantContext`] the call sites build from the facts
//! of the entities (copies, cheap for every hit and tick). Parts of `entity_properties` the
//! facts do not answer are split off when the data packs load and ask the entities themselves
//! through [`ContextWorld`], with the complete predicate loot and advancements use.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::RandomSource;
use hybrid_data::names;
pub use hybrid_item::item::slot_group_matches;
use serde_json::Value;

use hybrid_item::item::EquipmentSlot;
use hybrid_world::entity::EntityId;

mod enchantments;
pub use enchantments::slot_name;
mod requirement;
pub use requirement::*;

use crate::predicate::{EntityFacts, EntityTags, SourceFacts};
use hybrid_item::damage::DamageTypes;

/// `LevelBasedValue`.
#[derive(Clone, Debug, PartialEq)]
pub enum LevelBased {
    Constant(f32),
    Linear {
        base: f32,
        per_level: f32,
    },
    Clamped {
        value: Box<LevelBased>,
        min: f32,
        max: f32,
    },
    Fraction {
        numerator: Box<LevelBased>,
        denominator: Box<LevelBased>,
    },
    LevelsSquared {
        added: f32,
    },
    Lookup {
        values: Box<[f32]>,
        fallback: Box<LevelBased>,
    },
    Exponent {
        base: Box<LevelBased>,
        power: Box<LevelBased>,
    },
}

impl LevelBased {
    /// Parses a level based value (a number is a constant).
    pub fn parse(v: &Value) -> Option<LevelBased> {
        let f = |v: &Value| v.as_f64().map(|x| x as f32);
        if let Some(c) = f(v) {
            return Some(LevelBased::Constant(c));
        }
        let o = v.as_object()?;
        let sub = |k: &str| o.get(k).and_then(LevelBased::parse).map(Box::new);
        Some(
            match o.get("type")?.as_str()?.trim_start_matches("minecraft:") {
                "linear" => LevelBased::Linear {
                    base: f(o.get("base")?)?,
                    per_level: f(o.get("per_level_above_first")?)?,
                },
                "clamped" => LevelBased::Clamped {
                    value: sub("value")?,
                    min: f(o.get("min")?)?,
                    max: f(o.get("max")?)?,
                },
                "fraction" => LevelBased::Fraction {
                    numerator: sub("numerator")?,
                    denominator: sub("denominator")?,
                },
                "levels_squared" => LevelBased::LevelsSquared {
                    added: f(o.get("added")?)?,
                },
                "lookup" => LevelBased::Lookup {
                    values: o
                        .get("values")?
                        .as_array()?
                        .iter()
                        .map(f)
                        .collect::<Option<Vec<_>>>()?
                        .into(),
                    fallback: sub("fallback")?,
                },
                "exponent" => LevelBased::Exponent {
                    base: sub("base")?,
                    power: sub("power")?,
                },
                _ => return None,
            },
        )
    }

    /// `calculate(level)`.
    pub fn calculate(&self, level: i32) -> f32 {
        let lf = level as f32;
        match self {
            LevelBased::Constant(c) => *c,
            LevelBased::Linear { base, per_level } => base + per_level * (lf - 1.0),
            LevelBased::Clamped { value, min, max } => value.calculate(level).clamp(*min, *max),
            LevelBased::Fraction {
                numerator,
                denominator,
            } => {
                let d = denominator.calculate(level);
                if d == 0.0 {
                    0.0
                } else {
                    numerator.calculate(level) / d
                }
            }
            LevelBased::LevelsSquared { added } => lf * lf + added,
            LevelBased::Lookup { values, fallback } => usize::try_from(level - 1)
                .ok()
                .and_then(|i| values.get(i).copied())
                .unwrap_or_else(|| fallback.calculate(level)),
            LevelBased::Exponent { base, power } => hybrid_base::jmath::pow(
                f64::from(base.calculate(level)),
                f64::from(power.calculate(level)),
            ) as f32,
        }
    }
}

/// `EnchantmentValueEffect`.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueEffect {
    Add(LevelBased),
    Multiply(LevelBased),
    Set(LevelBased),
    RemoveBinomial(LevelBased),
    /// `exponential` (`ScaleExponentially`): `value · base^exponent`.
    Exponential {
        base: LevelBased,
        exponent: LevelBased,
    },
    AllOf(Vec<ValueEffect>),
}

impl ValueEffect {
    fn parse(v: &Value) -> Option<ValueEffect> {
        let o = v.as_object()?;
        let lb = |k: &str| o.get(k).and_then(LevelBased::parse);
        Some(
            match o.get("type")?.as_str()?.trim_start_matches("minecraft:") {
                "add" => ValueEffect::Add(lb("value")?),
                "multiply" => ValueEffect::Multiply(lb("factor")?),
                "set" => ValueEffect::Set(lb("value")?),
                "remove_binomial" => ValueEffect::RemoveBinomial(lb("chance")?),
                "exponential" => ValueEffect::Exponential {
                    base: lb("base")?,
                    exponent: lb("exponent")?,
                },
                "all_of" => ValueEffect::AllOf(
                    o.get("effects")?
                        .as_array()?
                        .iter()
                        .map(ValueEffect::parse)
                        .collect::<Option<Vec<_>>>()?,
                ),
                _ => return None,
            },
        )
    }

    /// `process(level, random, value)`.
    pub fn process(&self, level: i32, random: &mut dyn FloatRandom, value: f32) -> f32 {
        match self {
            ValueEffect::Add(v) => value + v.calculate(level),
            ValueEffect::Multiply(v) => value * v.calculate(level),
            ValueEffect::Set(v) => v.calculate(level),
            ValueEffect::RemoveBinomial(chance) => {
                remove_binomial(chance.calculate(level), random, value)
            }
            ValueEffect::Exponential { base, exponent } => {
                // `(float) (inputValue * Math.pow(base, exponent))` in double.
                let pow = hybrid_base::jmath::pow(
                    f64::from(base.calculate(level)),
                    f64::from(exponent.calculate(level)),
                );

                (f64::from(value) * pow) as f32
            }
            ValueEffect::AllOf(list) => list.iter().fold(value, |v, e| e.process(level, random, v)),
        }
    }
}

/// `RemoveBinomial.process(level, random, n)` with chance `p`: above 128 points (when both
/// sides of the split are at least 20) one Gaussian draw, else one float draw per point that
/// removes it below `p`.
#[allow(
    clippy::neg_cmp_op_on_partial_ord,
    reason = "Java's negated comparison, which lets NaN through like Vanilla"
)]
pub fn remove_binomial(p: f32, random: &mut dyn FloatRandom, n: f32) -> f32 {
    let mut drop: i32 = 0;
    if !(n <= 128.0) && !(n * p < 20.0) && !(n * (1.0 - p) < 20.0) {
        let miu = f64::from(n * p).floor();
        let sigma = f64::from(n * p * (1.0 - p)).sqrt();
        // `(int) Math.round(double)`, then `Math.clamp(long, 0, (int) n)`.
        let rounded = (miu + random.next_gaussian() * sigma + 0.5).floor() as i64;
        drop = rounded.clamp(0, i64::from(n as i32)) as i32;
    } else {
        let mut y = 0;
        while (y as f32) < n {
            if random.next_float() < p {
                drop += 1;
            }
            y += 1;
        }
    }
    n - drop as f32
}

/// The random numbers effects draw.
pub trait FloatRandom {
    fn next_float(&mut self) -> f32;
    fn next_gaussian(&mut self) -> f64;
}

impl<R: RandomSource> FloatRandom for R {
    #[inline]
    fn next_float(&mut self) -> f32 {
        RandomSource::next_float(self)
    }
    #[inline]
    fn next_gaussian(&mut self) -> f64 {
        RandomSource::next_gaussian(self)
    }
}

/// A random that meets every chance condition (0 is below any chance) and draws nothing from
/// the game's randoms: for values reported ahead of time, as the protection in the plugins'
/// damage event.
#[derive(Debug, Clone, Copy)]
pub struct MetChances;

impl FloatRandom for MetChances {
    #[inline]
    fn next_float(&mut self) -> f32 {
        0.0
    }
    #[inline]
    fn next_gaussian(&mut self) -> f64 {
        0.0
    }
}

/// Which entity of the context a requirement looks at (`LootContext.EntityTarget`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    This,
    Attacker,
    DirectAttacker,
    AttackingPlayer,
}

impl Target {
    fn parse(s: &str) -> Option<Target> {
        Some(match s {
            "this" => Target::This,
            "attacker" => Target::Attacker,
            "direct_attacker" => Target::DirectAttacker,
            "attacking_player" => Target::AttackingPlayer,
            _ => return None,
        })
    }
}

/// An effect with its requirements (`ConditionalEffect`).
#[derive(Clone, Debug, PartialEq)]
pub struct Conditional<T> {
    pub effect: T,
    pub requirements: Option<Requirement>,
}

/// `minecraft:post_attack` and `minecraft:projectile_spawned` entity effects the game runs.
#[derive(Clone, Debug, PartialEq)]
pub enum EntityEffect {
    /// `ignite`: sets the affected entity on fire for the given seconds.
    Ignite(LevelBased),
    /// `apply_mob_effect`: one of the effects with a duration (seconds) and amplifier between
    /// the bounds (Bane of Arthropods).
    ApplyMobEffect {
        effects: Vec<hybrid_item::effect::MobEffect>,
        min_duration: LevelBased,
        max_duration: LevelBased,
        min_amplifier: LevelBased,
        max_amplifier: LevelBased,
    },
    /// `damage_entity`: damage of a type between the bounds, caused by the enchanted item's
    /// owner (Thorns).
    DamageEntity {
        damage_type: String,
        min_damage: LevelBased,
        max_damage: LevelBased,
    },
    /// `change_item_damage`: the enchanted item loses durability.
    ChangeItemDamage(LevelBased),
    /// `explode` with the trigger block interaction and no damage (Wind Burst): a wind burst
    /// at the affected entity.
    WindBurst {
        radius: f32,
        knockback: LevelBased,
        sound: String,
    },
    /// `play_sound`: the sound of the enchantment level (the last one beyond the list), its
    /// volume and pitch drawn from the entity's random.
    PlaySound {
        sounds: Vec<String>,
        volume: super::world::FloatProvider,
        pitch: super::world::FloatProvider,
    },
    /// `spawn_particles`.
    SpawnParticles(Box<super::world::ParticleSpawn>),
    /// The effects that change the world (`replace_block`, `replace_disk`,
    /// `set_block_properties`, `run_function`, `summon_entity`, `explode`), run once the
    /// level is at hand ([`super::world::EnchantAction`]).
    World(Box<super::world::WorldEffect>),
    /// `attribute` (location based effects only): a modifier while the effect is active.
    Attribute(Box<LocationAttribute>),
    /// `apply_exhaustion`: a player's food exhaustion grows.
    ApplyExhaustion(LevelBased),
    /// `apply_impulse`: a push along `direction` turned by the entity's look, scaled per
    /// axis by `coordinate_scale` and by `magnitude` (Lunge).
    ApplyImpulse {
        direction: [f64; 3],
        coordinate_scale: [f64; 3],
        magnitude: LevelBased,
    },
    AllOf(Vec<EntityEffect>),
    /// Definitions that are not understood (unknown types, unsupported parts).
    Unsupported,
}

/// `EnchantmentAttributeEffect`: the modifier `id/<slot>` of an attribute.
#[derive(Clone, Debug, PartialEq)]
pub struct LocationAttribute {
    pub id: String,
    pub attribute: &'static str,
    pub amount: LevelBased,
    /// `AttributeModifier.Operation` ordinal.
    pub operation: u8,
}

impl EntityEffect {
    fn parse(v: &Value) -> EntityEffect {
        let Some(o) = v.as_object() else {
            return EntityEffect::Unsupported;
        };
        match o
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim_start_matches("minecraft:")
        {
            "ignite" => o
                .get("duration")
                .and_then(LevelBased::parse)
                .map_or(EntityEffect::Unsupported, EntityEffect::Ignite),
            "apply_mob_effect" => Self::parse_apply_mob_effect(o),
            "damage_entity" => {
                let lb = |k: &str| o.get(k).and_then(LevelBased::parse);
                match (
                    o.get("damage_type").and_then(Value::as_str),
                    lb("min_damage"),
                    lb("max_damage"),
                ) {
                    (Some(t), Some(min_damage), Some(max_damage)) => EntityEffect::DamageEntity {
                        damage_type: t.to_owned(),
                        min_damage,
                        max_damage,
                    },
                    _ => EntityEffect::Unsupported,
                }
            }
            "change_item_damage" => o
                .get("amount")
                .and_then(LevelBased::parse)
                .map_or(EntityEffect::Unsupported, EntityEffect::ChangeItemDamage),
            "explode" => Self::parse_explode(o),
            "play_sound" => Self::parse_play_sound(o),
            "apply_exhaustion" => o
                .get("amount")
                .and_then(LevelBased::parse)
                .map_or(EntityEffect::Unsupported, EntityEffect::ApplyExhaustion),
            "apply_impulse" => Self::parse_apply_impulse(o),
            "all_of" => EntityEffect::AllOf(
                o.get("effects")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(EntityEffect::parse).collect())
                    .unwrap_or_default(),
            ),
            "spawn_particles" => super::world::ParticleSpawn::parse(o)
                .map_or(EntityEffect::Unsupported, |p| {
                    EntityEffect::SpawnParticles(Box::new(p))
                }),
            "attribute" => Self::parse_attribute(o),
            kind => super::world::WorldEffect::parse(kind, o)
                .map_or(EntityEffect::Unsupported, |w| {
                    EntityEffect::World(Box::new(w))
                }),
        }
    }

    fn parse_apply_mob_effect(o: &serde_json::Map<String, Value>) -> EntityEffect {
        let names: Vec<&str> = match o.get("to_apply") {
            Some(Value::String(s)) => vec![s.as_str()],
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        let effects = names
            .iter()
            .filter_map(|n| hybrid_item::effect::MobEffect::by_name(n))
            .collect();
        let lb = |k: &str| o.get(k).and_then(LevelBased::parse);
        match (
            lb("min_duration"),
            lb("max_duration"),
            lb("min_amplifier"),
            lb("max_amplifier"),
        ) {
            (Some(min_duration), Some(max_duration), Some(min_amplifier), Some(max_amplifier)) => {
                EntityEffect::ApplyMobEffect {
                    effects,
                    min_duration,
                    max_duration,
                    min_amplifier,
                    max_amplifier,
                }
            }
            _ => EntityEffect::Unsupported,
        }
    }

    fn parse_explode(o: &serde_json::Map<String, Value>) -> EntityEffect {
        let trigger = o
            .get("block_interaction")
            .and_then(Value::as_str)
            .is_some_and(|b| b == "trigger");
        // The look of a wind charge burst (gusts, no block particles).
        let wind_look = o.get("small_particle").and_then(|p| p.get("type"))
            == Some(&Value::from(names::particle_type::GUST_EMITTER_SMALL))
            && o.get("large_particle").and_then(|p| p.get("type"))
                == Some(&Value::from(names::particle_type::GUST_EMITTER_LARGE))
            && o.get("block_particles")
                .is_none_or(|b| b.as_array().is_some_and(Vec::is_empty))
            && o.get("offset").is_none()
            && o.get("immune_blocks")
                .is_none_or(|b| b.as_str() == Some("#minecraft:blocks_wind_charge_explosions"));
        let harmless = o.get("attribute_to_user").is_none()
            && o.get("damage_type").is_none()
            && o.get("create_fire").is_none_or(|f| f == false);
        match (
            o.get("radius").and_then(LevelBased::parse),
            o.get("knockback_multiplier").and_then(LevelBased::parse),
            o.get("sound").and_then(Value::as_str),
        ) {
            (Some(radius), Some(knockback), Some(sound)) if trigger && harmless && wind_look => {
                EntityEffect::WindBurst {
                    radius: radius.calculate(1),
                    knockback,
                    sound: sound.to_owned(),
                }
            }
            _ => super::world::WorldEffect::parse("explode", o)
                .map_or(EntityEffect::Unsupported, |w| {
                    EntityEffect::World(Box::new(w))
                }),
        }
    }

    fn parse_play_sound(o: &serde_json::Map<String, Value>) -> EntityEffect {
        let f = |k: &str| o.get(k).map(super::world::FloatProvider::parse);
        let sounds: Vec<String> = match o.get("sound") {
            Some(Value::String(s)) => vec![s.clone()],
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        let one = super::world::FloatProvider::Constant(1.0);
        match (
            f("volume").unwrap_or(Some(one.clone())),
            f("pitch").unwrap_or(Some(one)),
        ) {
            (Some(volume), Some(pitch)) if !sounds.is_empty() => EntityEffect::PlaySound {
                sounds,
                volume,
                pitch,
            },
            _ => EntityEffect::Unsupported,
        }
    }

    fn parse_apply_impulse(o: &serde_json::Map<String, Value>) -> EntityEffect {
        let vec3 = |k: &str| {
            let a = o.get(k)?.as_array()?;
            match a.as_slice() {
                [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
                _ => None,
            }
        };
        match (
            vec3("direction"),
            vec3("coordinate_scale"),
            o.get("magnitude").and_then(LevelBased::parse),
        ) {
            (Some(direction), Some(coordinate_scale), Some(magnitude)) => {
                EntityEffect::ApplyImpulse {
                    direction,
                    coordinate_scale,
                    magnitude,
                }
            }
            _ => EntityEffect::Unsupported,
        }
    }

    fn parse_attribute(o: &serde_json::Map<String, Value>) -> EntityEffect {
        let attribute = o.get("attribute").and_then(Value::as_str).and_then(|name| {
            hybrid_data::entity::ATTRIBUTES
                .iter()
                .find(|a| hybrid_data::registry::is_identifier(a.name, name))
                .map(|a| a.name)
        });
        let operation = o.get("operation").and_then(Value::as_str).and_then(|op| {
            ["add_value", "add_multiplied_base", "add_multiplied_total"]
                .iter()
                .position(|x| *x == op)
                .and_then(|i| u8::try_from(i).ok())
        });
        match (
            o.get("id").and_then(Value::as_str),
            attribute,
            o.get("amount").and_then(LevelBased::parse),
            operation,
        ) {
            (Some(id), Some(attribute), Some(amount), Some(operation)) => {
                EntityEffect::Attribute(Box::new(LocationAttribute {
                    id: hybrid_data::registry::qualify(id).into_owned(),
                    attribute,
                    amount,
                    operation,
                }))
            }
            _ => EntityEffect::Unsupported,
        }
    }

    /// `PlaySoundEffect`'s sound for an enchantment level: the level's entry, the last one
    /// beyond the list.
    #[inline]
    pub fn sound_of_level(sounds: &[String], level: i32) -> Option<&str> {
        let i = usize::try_from(level.saturating_sub(1))
            .unwrap_or(0)
            .min(sounds.len().saturating_sub(1));
        sounds.get(i).map(String::as_str)
    }

    /// The seconds the affected entity burns (the longest `ignite`), if any.
    pub fn ignite_seconds(&self, level: i32) -> Option<f32> {
        match self {
            EntityEffect::Ignite(d) => Some(d.calculate(level)),
            EntityEffect::AllOf(l) => l
                .iter()
                .filter_map(|e| e.ignite_seconds(level))
                .reduce(f32::max),
            _ => None,
        }
    }
}

/// Who is enchanted / affected by a post attack effect (`EnchantmentTarget`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Party {
    Attacker,
    DamagingEntity,
    Victim,
}

impl Party {
    fn parse(v: Option<&Value>) -> Option<Party> {
        Some(match v?.as_str()? {
            "attacker" => Party::Attacker,
            "damaging_entity" => Party::DamagingEntity,
            "victim" => Party::Victim,
            _ => return None,
        })
    }
}

/// One `minecraft:post_attack` entry.
#[derive(Clone, Debug, PartialEq)]
pub struct PostAttack {
    pub enchanted: Party,
    pub affected: Party,
    pub effect: EntityEffect,
    pub requirements: Option<Requirement>,
}

/// One `minecraft:equipment_drops` entry (`TargetedConditionalEffect.equipmentDropsCodec`:
/// `enchanted` is the attacker or the victim, the affected party is always the victim).
#[derive(Clone, Debug, PartialEq)]
pub struct EquipmentDrop {
    pub enchanted: Party,
    pub effect: ValueEffect,
    pub requirements: Option<Requirement>,
}

/// One `minecraft:attributes` entry.
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeEffect {
    /// The modifier's id; the slot's name is appended (`idForSlot`).
    pub id: String,
    pub attribute: &'static str,
    pub amount: LevelBased,
    /// `AttributeModifier.Operation` ordinal.
    pub operation: u8,
}

/// `CrossbowItem.ChargingSounds`: the sound ids of the loading stages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChargingSounds {
    pub start: Option<String>,
    pub mid: Option<String>,
    pub end: Option<String>,
}

impl ChargingSounds {
    fn parse(v: &Value) -> Option<ChargingSounds> {
        let o = v.as_object()?;
        let s = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(ChargingSounds {
            start: s("start"),
            mid: s("mid"),
            end: s("end"),
        })
    }
}

/// The parsed combat effects of one enchantment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Enchantment {
    pub id: String,
    /// `slots` as `EquipmentSlotGroup` ordinals.
    pub slots: Vec<u8>,
    pub damage: Vec<Conditional<ValueEffect>>,
    pub knockback: Vec<Conditional<ValueEffect>>,
    pub damage_protection: Vec<Conditional<ValueEffect>>,
    /// `minecraft:damage_immunity` (Frost Walker against `#burn_from_stepping`).
    pub damage_immunity: Vec<Conditional<()>>,
    /// Whether a requirement of the two above reads the entities behind the damage
    /// ([`Enchantments::new`]).
    pub defence_reads_attacker: bool,
    /// Whether a requirement of the two above asks the entities themselves
    /// ([`Requirement::reads_world`]).
    pub defence_reads_world: bool,
    pub armor_effectiveness: Vec<Conditional<ValueEffect>>,
    pub smash_damage_per_fallen_block: Vec<Conditional<ValueEffect>>,
    pub post_attack: Vec<PostAttack>,
    pub projectile_spawned: Vec<Conditional<EntityEffect>>,
    pub attributes: Vec<AttributeEffect>,
    /// `minecraft:crossbow_charge_time` (one effect without requirements).
    pub crossbow_charge_time: Option<ValueEffect>,
    /// `minecraft:crossbow_charging_sounds`, one entry per level.
    pub crossbow_charging_sounds: Vec<ChargingSounds>,
    pub projectile_count: Vec<Conditional<ValueEffect>>,
    pub projectile_spread: Vec<Conditional<ValueEffect>>,
    pub projectile_piercing: Vec<Conditional<ValueEffect>>,
    pub ammo_use: Vec<Conditional<ValueEffect>>,
    /// `minecraft:item_damage` (Unbreaking).
    pub item_damage: Vec<Conditional<ValueEffect>>,
    /// `minecraft:trident_spin_attack_strength` (Riptide).
    pub trident_spin_attack_strength: Option<ValueEffect>,
    /// `minecraft:trident_sound`, one sound per level.
    pub trident_sound: Vec<String>,
    /// `minecraft:trident_return_acceleration` (Loyalty).
    pub trident_return_acceleration: Vec<Conditional<ValueEffect>>,
    /// `minecraft:fishing_time_reduction` (Lure).
    pub fishing_time_reduction: Vec<Conditional<ValueEffect>>,
    /// `minecraft:fishing_luck_bonus` (Luck of the Sea).
    pub fishing_luck_bonus: Vec<Conditional<ValueEffect>>,
    /// `minecraft:hit_block` (Channeling on lightning rods).
    pub hit_block: Vec<Conditional<EntityEffect>>,
    /// `minecraft:post_piercing_attack` (Lunge).
    pub post_piercing_attack: Vec<Conditional<EntityEffect>>,
    pub block_experience: Vec<Conditional<ValueEffect>>,
    /// `minecraft:mob_experience` (no Vanilla enchantment has it; data packs can add it).
    pub mob_experience: Vec<Conditional<ValueEffect>>,
    /// `minecraft:equipment_drops` (Looting).
    pub equipment_drops: Vec<EquipmentDrop>,
    /// `minecraft:prevent_armor_change` (Curse of Binding).
    pub prevent_armor_change: bool,
    /// `minecraft:prevent_equipment_drop` (Curse of Vanishing).
    pub prevent_equipment_drop: bool,
    /// `minecraft:tick` (Soul Speed's particles and sound).
    pub tick: Vec<Conditional<EntityEffect>>,
    /// `minecraft:location_changed` (Frost Walker, Soul Speed).
    pub location_changed: Vec<Conditional<EntityEffect>>,
}

/// `EquipmentSlotGroup` names in ordinal order.
const SLOT_GROUPS: [&str; 11] = [
    "any", "mainhand", "offhand", "hand", "feet", "legs", "chest", "head", "armor", "body",
    "saddle",
];

fn conditionals<T>(
    v: Option<&Value>,
    cx: Parsing<'_, '_>,
    parse: impl Fn(&Value) -> Option<T>,
) -> Vec<Conditional<T>> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some(Conditional {
                effect: parse(e.get("effect")?)?,
                requirements: requirements(e, cx),
            })
        })
        .collect()
}

fn requirements(effect: &Value, cx: Parsing<'_, '_>) -> Option<Requirement> {
    effect
        .get("requirements")
        .map(|r| Requirement::parse(r, cx))
}

/// The `minecraft:attributes` effects.
fn attribute_effects(v: Option<&Value>) -> Vec<AttributeEffect> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let name = e.get("attribute")?.as_str()?;
            let attribute = hybrid_data::entity::ATTRIBUTES
                .iter()
                .find(|a| a.name == name)?
                .name;
            let op = e.get("operation")?.as_str()?;
            let operation = ["add_value", "add_multiplied_base", "add_multiplied_total"]
                .iter()
                .position(|x| *x == op)?;
            Some(AttributeEffect {
                id: e.get("id")?.as_str()?.to_owned(),
                attribute,
                amount: LevelBased::parse(e.get("amount")?)?,
                operation: u8::try_from(operation).ok()?,
            })
        })
        .collect()
}

impl Enchantment {
    /// Parses an enchantment definition; a requirement with a part that is not supported never
    /// holds and logs a warning. `predicates` gives the predicates of the data packs by id.
    pub fn parse<'p>(
        id: &str,
        v: &Value,
        predicates: &dyn Fn(&str) -> Option<&'p Value>,
    ) -> Enchantment {
        let slots = match v.get("slots") {
            Some(Value::String(s)) => vec![s.as_str()],
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        }
        .into_iter()
        .filter_map(|s| SLOT_GROUPS.iter().position(|g| *g == s))
        .filter_map(|i| u8::try_from(i).ok())
        .collect();
        let empty = Value::Null;
        let effects = v.get("effects").unwrap_or(&empty);
        let get = |k: &str| effects.get(k);
        let report = |what: &str| {
            log::warn!("enchantment {id}: {what} is not supported, the requirement never holds");
        };
        let cx = Parsing::new(&report, predicates);
        let values = |k: &str| conditionals(get(k), cx, ValueEffect::parse);
        let post_attack = get(names::enchantment_effect_component_type::POST_ATTACK)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|e| {
                Some(PostAttack {
                    enchanted: Party::parse(e.get("enchanted"))?,
                    affected: Party::parse(e.get("affected"))?,
                    effect: EntityEffect::parse(e.get("effect")?),
                    requirements: requirements(e, cx),
                })
            })
            .collect();
        let equipment_drops = get(names::enchantment_effect_component_type::EQUIPMENT_DROPS)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|e| {
                Some(EquipmentDrop {
                    enchanted: Party::parse(e.get("enchanted"))
                        .filter(|p| *p != Party::DamagingEntity)?,
                    effect: ValueEffect::parse(e.get("effect")?)?,
                    requirements: requirements(e, cx),
                })
            })
            .collect();
        Enchantment {
            id: id.to_owned(),
            slots,
            damage: values(names::enchantment_effect_component_type::DAMAGE),
            knockback: values(names::enchantment_effect_component_type::KNOCKBACK),
            damage_protection: values(names::enchantment_effect_component_type::DAMAGE_PROTECTION),
            damage_immunity: conditionals(
                get(names::enchantment_effect_component_type::DAMAGE_IMMUNITY),
                cx,
                |_| Some(()),
            ),
            defence_reads_attacker: false,
            defence_reads_world: false,
            armor_effectiveness: values(
                names::enchantment_effect_component_type::ARMOR_EFFECTIVENESS,
            ),
            smash_damage_per_fallen_block: values(
                names::enchantment_effect_component_type::SMASH_DAMAGE_PER_FALLEN_BLOCK,
            ),
            post_attack,
            projectile_spawned: conditionals(
                get(names::enchantment_effect_component_type::PROJECTILE_SPAWNED),
                cx,
                |e| Some(EntityEffect::parse(e)),
            ),
            attributes: attribute_effects(get(
                names::enchantment_effect_component_type::ATTRIBUTES,
            )),
            crossbow_charge_time: get(
                names::enchantment_effect_component_type::CROSSBOW_CHARGE_TIME,
            )
            .and_then(ValueEffect::parse),
            crossbow_charging_sounds: get(
                names::enchantment_effect_component_type::CROSSBOW_CHARGING_SOUNDS,
            )
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(ChargingSounds::parse).collect())
            .unwrap_or_default(),
            projectile_count: values(names::enchantment_effect_component_type::PROJECTILE_COUNT),
            projectile_spread: values(names::enchantment_effect_component_type::PROJECTILE_SPREAD),
            projectile_piercing: values(
                names::enchantment_effect_component_type::PROJECTILE_PIERCING,
            ),
            ammo_use: values(names::enchantment_effect_component_type::AMMO_USE),
            item_damage: values(names::enchantment_effect_component_type::ITEM_DAMAGE),
            trident_spin_attack_strength: get(
                names::enchantment_effect_component_type::TRIDENT_SPIN_ATTACK_STRENGTH,
            )
            .and_then(ValueEffect::parse),
            trident_sound: get(names::enchantment_effect_component_type::TRIDENT_SOUND)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            trident_return_acceleration: values(
                names::enchantment_effect_component_type::TRIDENT_RETURN_ACCELERATION,
            ),
            fishing_time_reduction: values(
                names::enchantment_effect_component_type::FISHING_TIME_REDUCTION,
            ),
            fishing_luck_bonus: values(
                names::enchantment_effect_component_type::FISHING_LUCK_BONUS,
            ),
            hit_block: conditionals(
                get(names::enchantment_effect_component_type::HIT_BLOCK),
                cx,
                |e| Some(EntityEffect::parse(e)),
            ),
            post_piercing_attack: conditionals(
                get(names::enchantment_effect_component_type::POST_PIERCING_ATTACK),
                cx,
                |e| Some(EntityEffect::parse(e)),
            ),
            block_experience: values(names::enchantment_effect_component_type::BLOCK_EXPERIENCE),
            mob_experience: values(names::enchantment_effect_component_type::MOB_EXPERIENCE),
            equipment_drops,
            prevent_armor_change: get(
                names::enchantment_effect_component_type::PREVENT_ARMOR_CHANGE,
            )
            .is_some(),
            prevent_equipment_drop: get(
                names::enchantment_effect_component_type::PREVENT_EQUIPMENT_DROP,
            )
            .is_some(),
            tick: conditionals(
                get(names::enchantment_effect_component_type::TICK),
                cx,
                |e| Some(EntityEffect::parse(e)),
            ),
            location_changed: conditionals(
                get(names::enchantment_effect_component_type::LOCATION_CHANGED),
                cx,
                |e| Some(EntityEffect::parse(e)),
            ),
        }
    }

    /// Whether the enchantment works in an equipment slot (`matchingSlot`).
    #[inline]
    pub fn works_in(&self, slot: EquipmentSlot) -> bool {
        self.slots.iter().any(|&g| slot_group_matches(g, slot))
    }
}

/// The level of the location predicates of requirements.
pub trait LocationWorld {
    /// `LocationPredicate.matches(level, x, y, z)`.
    fn location_matches(
        &self,
        predicate: &crate::advancements::predicate::LocationPredicate,
        at: hybrid_base::Vec3,
    ) -> bool;

    /// `Entity.getOnPos(offset)` of an entity at `pos` with that `mainSupportingBlockPos`.
    fn on_pos(
        &self,
        pos: hybrid_base::Vec3,
        supporting: Option<hybrid_base::BlockPos>,
        offset: f32,
    ) -> hybrid_base::BlockPos;
}

/// The entities of the contexts for the parts of `entity_properties` their facts do not answer:
/// asked only when such a requirement is tested.
pub trait ContextWorld: std::fmt::Debug {
    /// `EntityPredicate.matches(level, origin, entity)`.
    fn entity_matches(
        &self,
        entity: EntityId,
        predicate: &crate::advancements::predicate::EntityPredicate,
        origin: Option<hybrid_base::Vec3>,
    ) -> bool;
}

/// The entities of a context behind its facts.
#[derive(Clone, Copy, Debug, Default)]
pub struct ContextEntities<'a> {
    pub this: Option<EntityId>,
    /// `attacking_entity`, a player also `attacking_player`.
    pub attacker: Option<EntityId>,
    pub direct_attacker: Option<EntityId>,
    /// `None`: requirements that ask it do not hold.
    pub world: Option<&'a dyn ContextWorld>,
}

/// The answers to the tests of entities ([`Requirement::EntityFull`]) of some effects, taken
/// while the entities are at hand for a context that outlives them.
#[derive(Debug)]
pub struct WorldAnswers<'a>(
    Vec<(
        EntityId,
        &'a crate::advancements::predicate::EntityPredicate,
        bool,
    )>,
);

impl ContextWorld for WorldAnswers<'_> {
    fn entity_matches(
        &self,
        entity: EntityId,
        predicate: &crate::advancements::predicate::EntityPredicate,
        _origin: Option<hybrid_base::Vec3>,
    ) -> bool {
        let answer = self
            .0
            .iter()
            .find(|(e, p, _)| *e == entity && std::ptr::eq(*p, predicate));
        answer.is_some_and(|(_, _, matches)| *matches)
    }
}

/// The entities and damage of one enchantment evaluation (`Enchantment.damageContext`).
pub struct EnchantContext<'a> {
    pub types: &'a DamageTypes,
    pub tags: &'a dyn EntityTags,
    /// The victim (`this`).
    pub this: Option<EntityFacts>,
    pub attacker: Option<EntityFacts>,
    pub direct_attacker: Option<EntityFacts>,
    pub attacking_player: Option<EntityFacts>,
    pub source: Option<SourceFacts>,
    /// `weather_check`: the level rains / thunders.
    pub raining: bool,
    pub thundering: bool,
    /// The origin (`location_check`, `distance`) and the level it is in.
    pub location: Option<(hybrid_base::Vec3, &'a dyn LocationWorld)>,
    pub entities: ContextEntities<'a>,
    /// `enchantment_active` of the location based effects.
    pub enchantment_active: Option<bool>,
    /// `block_state`: the hit block of `hit_block`.
    pub block_state: Option<hybrid_data::block::BlockState>,
}

impl EnchantContext<'_> {
    fn entity_of(&self, target: Target) -> Option<EntityId> {
        let e = &self.entities;
        match target {
            Target::This => e.this,
            Target::Attacker => e.attacker,
            Target::DirectAttacker => e.direct_attacker,
            Target::AttackingPlayer => self.attacking_player.and(e.attacker),
        }
    }

    /// `LootItemEntityPropertyCondition.test` of a part the facts do not answer; a missing
    /// entity never matches.
    fn entity_matches(
        &self,
        target: Target,
        predicate: &crate::advancements::predicate::EntityPredicate,
    ) -> bool {
        let origin = self.location.map(|(at, _)| at);
        self.entity_of(target)
            .zip(self.entities.world)
            .is_some_and(|(id, world)| world.entity_matches(id, predicate, origin))
    }
}

impl std::fmt::Debug for EnchantContext<'_> {
    #[inline]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnchantContext")
            .field("this", &self.this)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

/// All enchantments of the data packs by registry id.
#[derive(Clone, Debug, Default)]
pub struct Enchantments {
    pub list: Vec<Enchantment>,
    /// Whether any enchantment has [`Enchantment::defence_reads_attacker`].
    pub defence_reads_attacker: bool,
    /// Whether a requirement of an enchantment that works for a player of its own (defence and
    /// location based effects) asks the entities themselves: the player's entity and data must
    /// be put back for it.
    pub player_reads_world: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoTags;
    impl EntityTags for NoTags {
        fn entity_in_tag(&self, _: hybrid_data::entity::EntityTypeId, t: &str) -> bool {
            t == "minecraft:sensitive_to_smite"
        }
    }

    #[test]
    fn level_based_values() {
        let v: Value = serde_json::json!({"type": "minecraft:fraction",
            "numerator": {"type": "minecraft:linear", "base": 1.0, "per_level_above_first": 1.0},
            "denominator": {"type": "minecraft:linear", "base": 2.0, "per_level_above_first": 1.0}});
        let lb = LevelBased::parse(&v).expect("parses");
        assert!((lb.calculate(3) - 0.75).abs() < 1e-6);
        let lin = LevelBased::Linear {
            base: 1.0,
            per_level: 0.5,
        };
        assert!((lin.calculate(5) - 3.0).abs() < 1e-6);
    }

    #[test]
    fn smite_only_hits_undead() {
        let data: Option<&crate::GameData> = None;
        let json = serde_json::json!({"slots": ["mainhand"], "effects": {"minecraft:damage": [{
            "effect": {"type": "minecraft:add", "value": {"type": "minecraft:linear", "base": 2.5, "per_level_above_first": 2.5}},
            "requirements": {"type": "minecraft:entity_properties", "entity": "this",
                "predicate": {"minecraft:entity_type": "#minecraft:sensitive_to_smite"}}}]}});
        let e = Enchantment::parse("minecraft:smite", &json, &|_| None);
        let types = DamageTypes::built_in();
        let cx = EnchantContext {
            types: &types,
            tags: &NoTags,
            this: Some(EntityFacts {
                kind: Some(hybrid_data::entity::ids::ZOMBIE),
                ..EntityFacts::default()
            }),
            attacker: None,
            direct_attacker: None,
            attacking_player: None,
            source: None,
            raining: false,
            thundering: false,
            location: None,
            entities: ContextEntities::default(),
            enchantment_active: None,
            block_state: None,
        };
        let mut r = hybrid_base::random::LegacyRandom::new(1);
        let c = &e.damage[0];
        assert!(
            c.requirements
                .as_ref()
                .is_some_and(|q| q.test(data, &cx, 2, &mut r))
        );
        assert!((c.effect.process(2, &mut r, 7.0) - 12.0).abs() < 1e-6);
    }
}

#[cfg(test)]
mod value_tests {
    use super::*;

    /// `ScaleExponentially.process`: 10 · 2^3 = 80 (I4-11 of #272).
    #[test]
    fn world_effects_parse() {
        fn unsupported(e: &EntityEffect) -> bool {
            match e {
                EntityEffect::AllOf(l) => l.iter().any(unsupported),
                EntityEffect::Unsupported => true,
                _ => false,
            }
        }
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../hybrid-test/datapacks/enchant_effects/data/hybrid_test/enchantment/"
        );
        for name in ["blast", "stomp", "pulse", "shatter"] {
            let text = hybrid_platform::fs::read_to_string(format!("{dir}{name}.json"))
                .unwrap_or_default();
            let json: Value = serde_json::from_str(&text).unwrap_or_default();
            let e = Enchantment::parse(name, &json, &|_| None);
            let effects: Vec<&EntityEffect> = e
                .post_attack
                .iter()
                .map(|p| &p.effect)
                .chain(e.tick.iter().map(|c| &c.effect))
                .chain(e.location_changed.iter().map(|c| &c.effect))
                .chain(e.hit_block.iter().map(|c| &c.effect))
                .collect();
            assert!(!effects.is_empty(), "{name}");
            assert!(
                !effects.iter().any(|e| unsupported(e)),
                "{name}: {effects:?}"
            );
        }
    }

    /// Every part of a block predicate is read; a part that is not understood is never dropped,
    /// also not inside a `not`.
    #[test]
    fn block_predicates_drop_nothing() {
        use super::super::world::BlockTest;
        let fluid = |state: Value| {
            BlockTest::parse(&serde_json::json!({"type": "minecraft:matching_fluids",
                "fluids": "minecraft:water", "state": state}))
        };
        let source = fluid(serde_json::json!({"source": "true"}));
        assert!(
            matches!(&source, BlockTest::MatchingFluids(_, _, state) if state.len() == 1),
            "{source:?}"
        );
        assert_eq!(
            fluid(serde_json::json!({"source": [1]})),
            BlockTest::Unsupported
        );
        assert!(matches!(
            BlockTest::parse(&serde_json::json!({"type": "minecraft:below_heightmap",
                "heightmap": "WORLD_SURFACE"})),
            BlockTest::BelowHeightmap(_)
        ));
        let unknown = serde_json::json!({"type": "minecraft:not",
            "predicate": {"type": "minecraft:unknown"}});
        assert_eq!(BlockTest::parse(&unknown), BlockTest::Unsupported);
    }

    /// Every field of a `location_check` is read; one that is not valid is reported by name and
    /// turns the requirement off, also around an inversion.
    #[test]
    fn location_checks_drop_nothing() {
        let reported = std::cell::RefCell::new(Vec::new());
        let report = |what: &str| reported.borrow_mut().push(what.to_owned());
        let parse = |v: Value| Requirement::parse(&v, Parsing::new(&report, &|_| None));
        let full = serde_json::json!({"type": "minecraft:location_check", "offsetY": -1,
            "predicate": {"position": {"y": {"min": 0}}, "biomes": "#minecraft:is_ocean",
                "structures": "minecraft:monument", "dimension": "minecraft:overworld",
                "smokey": false, "light": {"light": {"max": 7}}, "can_see_sky": true,
                "block": {"blocks": ["minecraft:stone"], "state": {"lit": "true"}},
                "fluid": {"fluids": "minecraft:water", "state": {"source": "true"}}}});
        assert!(matches!(
            parse(full),
            Requirement::LocationCheck(Some(_), [0, -1, 0])
        ));
        assert!(reported.borrow().is_empty(), "{reported:?}");
        let bad = serde_json::json!({"type": "minecraft:inverted", "term": {
            "type": "minecraft:all_of", "terms": [{"type": "minecraft:location_check",
                "predicate": {"smokey": "yes", "can_see_sky": true}}]}});
        assert_eq!(parse(bad), Requirement::Unsupported);
        assert_eq!(reported.borrow().len(), 1, "{reported:?}");
        assert!(reported.borrow()[0].contains("`smokey`"), "{reported:?}");
    }

    /// The location parts of `entity_properties` read every field; a part that is not
    /// supported is reported by name and turns the requirement off, also around an inversion.
    #[test]
    fn entity_properties_drop_nothing() {
        let reported = std::cell::RefCell::new(Vec::new());
        let report = |what: &str| reported.borrow_mut().push(what.to_owned());
        let named = serde_json::json!({"type": "minecraft:entity_properties", "entity": "this",
            "predicate": {"minecraft:team": 3}});
        let itself = serde_json::json!(["test:itself"]);
        let predicates = |id: &str| match id {
            "test:named" => Some(&named),
            "test:itself" => Some(&itself),
            _ => None,
        };
        let cx = Parsing::new(&report, &predicates);
        let parse = |predicate: Value| {
            let v = serde_json::json!({"type": "minecraft:inverted", "term": {
                "type": "minecraft:entity_properties", "entity": "this", "predicate": predicate}});
            Requirement::parse(&v, cx)
        };
        let location = serde_json::json!({"position": {"y": {"min": 0}},
            "biomes": "#minecraft:is_ocean", "structures": "minecraft:monument",
            "dimension": "minecraft:overworld", "smokey": false, "light": {"light": {"max": 7}},
            "block": {"blocks": ["minecraft:stone"], "state": {"lit": "true"}},
            "fluid": {"fluids": "minecraft:water"}, "can_see_sky": true});
        let all = parse(
            serde_json::json!({"location": location, "stepping_on": location,
            "minecraft:movement_affected_by": location, "distance": {"absolute": {"max": 3}}}),
        );
        assert!(matches!(all, Requirement::Inverted(_)), "{all:?}");
        assert!(reported.borrow().is_empty(), "{reported:?}");
        let bad = parse(
            serde_json::json!({"minecraft:team": "red", "location": location,
            "minecraft:slots": {"weapon.third": {}},
            "stepping_on": {"light": 3, "can_see_sky": true}}),
        );
        assert_eq!(bad, Requirement::Unsupported);
        for id in ["test:named", "test:itself", "test:missing"] {
            let r = Requirement::parse(&Value::from(id), cx);
            assert!(!format!("{r:?}").contains("Entity"), "{r:?}");
        }
        let reported = reported.borrow();
        assert_eq!(reported.len(), 5, "{reported:?}");
        assert!(reported.iter().any(|r| r.contains("`minecraft:slots`")));
        for (part, id) in [("`minecraft:team`", "named"), ("inside itself", "itself")] {
            let of = |r: &&String| r.contains(part) && r.contains(id);
            assert!(reported.iter().any(|r| of(&r)), "{reported:?}");
        }
        assert!(reported.iter().any(|r| r.contains("`test:missing`")));
        assert!(
            reported
                .iter()
                .any(|r| r.contains("`light`") && r.contains("`stepping_on`"))
        );
    }

    #[test]
    fn exponential_value_effect() {
        let e = serde_json::json!({"type": "minecraft:exponential", "base": 2.0, "exponent": 3.0});
        let parsed = ValueEffect::parse(&e).expect("exponential");
        let mut r = hybrid_base::random::LegacyRandom::new(0);
        assert!((parsed.process(1, &mut r, 10.0) - 80.0).abs() < 1e-6);
    }
}
