//! The parts of `Entity.load` / `saveWithoutId` that every kind has (flags, portal cooldown,
//! custom data), a mob's `DeathLootTable` and `attributes`, and how Vanilla reads numbers.
//!
//! Vanilla's `ValueInput` getters and the `Codec` number codecs take every numeric tag type
//! (`NumericTag`); a floating point value read as an integer is floored.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_data::entity::EntityTypeId;
use hybrid_data::registry::qualify;
use hybrid_nbt::{Compound, List, Tag};

use super::{Kind, MobData};
use crate::effect::attribute::{Attribute, Modifier};
use crate::effect::{MobEffect, Operation};
pub use crate::entity_nbt::*;

pub use crate::state::mob::entity_nbt::{NbtAttribute, NbtAttributes};

impl NbtAttributes {
    /// The entry of `attribute`, added with `base` if there is none.
    pub fn entry(&mut self, attribute: Attribute, base: f64) -> &mut NbtAttribute {
        let i = if let Some(i) = self.0.iter().position(|a| a.attribute == attribute) {
            i
        } else {
            self.0.push(NbtAttribute {
                attribute,
                base,
                modifiers: Vec::new(),
            });
            self.0.len() - 1
        };
        &mut self.0[i]
    }
}

const OPERATIONS: [(&str, Operation); 3] = [
    ("add_value", Operation::AddValue),
    ("add_multiplied_base", Operation::AddMultipliedBase),
    ("add_multiplied_total", Operation::AddMultipliedTotal),
];

fn attribute_of(kind: EntityTypeId, name: &str) -> Option<Attribute> {
    let id = hybrid_data::registry::ATTRIBUTE.id(name)?;
    // `AttributeMap.apply`: only the attributes the type has.
    kind.info()
        .attributes
        .iter()
        .any(|&(a, _)| a == id)
        .then(|| u8::try_from(id).ok().map(Attribute))
        .flatten()
}

fn read_modifier(attribute: Attribute, tag: &Tag) -> Option<Modifier> {
    let Tag::Compound(c) = tag else {
        return None;
    };
    let operation = c.get("operation").and_then(Tag::as_str)?;
    Some(Modifier {
        attribute,
        id: qualify(c.get("id").and_then(Tag::as_str)?).into(),
        amount: get_double(c, "amount")?,
        operation: OPERATIONS.iter().find(|(n, _)| *n == operation)?.1,
    })
}

/// Whether `effect` gives this modifier.
fn gives(effect: MobEffect, x: &Modifier) -> bool {
    let given = effect.info().modifiers;
    given
        .iter()
        .any(|t| t.attribute == x.attribute && t.id == &*x.id)
}

/// Whether a mob effect gives this modifier: it goes with the effect, so it is kept with the
/// entity's effects ([`crate::effect::ActiveEffects::save_modifiers`]) and not by itself.
fn of_effect(x: &Modifier) -> bool {
    crate::effect::all().any(|e| gives(e, x))
}

/// The entries of the `attributes` list for the attributes an entity of `kind` has, without the
/// modifiers of its effects.
pub fn read_attributes(kind: EntityTypeId, tag: Option<&Tag>) -> Vec<NbtAttribute> {
    let mut list = read_all_attributes(kind, tag);
    for a in &mut list {
        a.modifiers.retain(|x| !of_effect(x));
    }
    list
}

fn read_all_attributes(kind: EntityTypeId, tag: Option<&Tag>) -> Vec<NbtAttribute> {
    let Some(Tag::List(List(list))) = tag else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|t| {
            let Tag::Compound(c) = t else {
                return None;
            };
            let attribute = attribute_of(kind, c.get("id").and_then(Tag::as_str)?)?;
            let modifiers = match c.get("modifiers") {
                Some(Tag::List(List(l))) => l
                    .iter()
                    .filter_map(|t| read_modifier(attribute, t))
                    .collect(),
                _ => Vec::new(),
            };
            Some(NbtAttribute {
                attribute,
                base: get_double(c, "base").unwrap_or(0.0),
                modifiers,
            })
        })
        .collect()
}

/// Whether the mob sets this modifier itself when it loads, so that a saved one is dropped:
/// `Zombie.setBaby` replaces the speed bonus old releases (1.12) saved.
fn set_on_load(kind: Kind, id: &str) -> bool {
    super::fam::undead::zombies::is_zombie(kind) && id == "minecraft:baby"
}

/// `AttributeMap.apply` of the `attributes` list: base values replace, modifiers are added.
/// Base values of attributes without an `Attrs` field go to the modifiers' own base values.
pub fn load_attributes(m: &mut MobData, tag: Option<&Tag>) {
    for a in read_attributes(m.kind.type_id(), tag) {
        let base = a.attribute.sanitize(a.base);
        if !crate::effect::living::set_mob_attribute_base(m, a.attribute, base)
            && base != a.attribute.base_of(m.kind.type_id())
        {
            m.effects.modifiers.set_base(a.attribute, base);
        }
        for x in a.modifiers.iter().filter(|x| !set_on_load(m.kind, &x.id)) {
            m.effects
                .modifiers
                .set(a.attribute, &x.id, x.amount, x.operation);
        }
    }
    let dirty = m.effects.modifiers.take_dirty();
    if !dirty.is_empty() {
        crate::effect::living::apply_mob_modifiers(m, &dirty);
        // The next effect sync tells the trackers.
        for a in dirty {
            m.effects.modifiers.touch(a);
        }
    }
}

/// The `active_effects` of a saved mob and the saved modifiers of effects. Vanilla adds none for the
/// effects it loads and takes none away for those the NBT lacks: an effect given by NBT changes no
/// attribute, and one removed by NBT leaves its change. Whether there were any of either.
pub fn load_effects(m: &mut MobData, tag: &Compound) -> bool {
    m.effects.load_list(tag.get("active_effects"));
    let mut any = !m.effects.is_empty();
    for a in read_all_attributes(m.kind.type_id(), tag.get("attributes")) {
        for x in a.modifiers {
            if of_effect(&x) {
                any = true;
                m.effects
                    .modifiers
                    .set(x.attribute, &x.id, x.amount, x.operation);
            }
        }
    }
    any
}

impl NbtAttributes {
    /// Keeps what the `attributes` list of a mob of `kind` says, for its save.
    pub fn read(&mut self, kind: Kind, tag: Option<&Tag>) {
        self.read_type(kind.type_id(), tag);
        for a in &mut self.0 {
            a.modifiers.retain(|x| !set_on_load(kind, &x.id));
        }
        // The shulker's covered armour comes and goes with its shell (saved from the mob).
        if kind == Kind::Shulker
            && let Some(a) = self.get_mut(Attribute::ARMOR)
        {
            a.modifiers
                .retain(|x| &*x.id != super::fam::illager::shulker::COVERED_ARMOR);
        }
    }

    /// The amount of the follow range's `random_spawn_bonus` (`Mob.finalizeSpawn`), 0 without.
    pub fn spawn_bonus(&self) -> f64 {
        self.0
            .iter()
            .filter(|a| a.attribute == Attribute::FOLLOW_RANGE)
            .flat_map(|a| &a.modifiers)
            .find(|x| &*x.id == "minecraft:random_spawn_bonus")
            .map_or(0.0, |x| x.amount)
    }

    /// [`Self::read`] for an entity type (players).
    pub fn read_type(&mut self, kind: EntityTypeId, tag: Option<&Tag>) {
        for a in read_attributes(kind, tag) {
            let entry = self.entry(a.attribute, a.base);
            entry.base = a.base;
            for x in a.modifiers {
                match entry.modifiers.iter_mut().find(|y| y.id == x.id) {
                    Some(y) => *y = x,
                    None => entry.modifiers.push(x),
                }
            }
        }
    }

    /// Adds the kept attributes to the `attributes` list of `out` (a kind may have written
    /// some of its base values already: those are the current ones).
    pub fn save(&self, out: &mut Compound) {
        if self.0.is_empty() {
            return;
        }
        let mut list = match out.remove("attributes") {
            Some(Tag::List(List(l))) => l,
            _ => Vec::new(),
        };
        for a in &self.0 {
            let name = a.attribute.name();
            let i = list.iter().position(
                |t| matches!(t, Tag::Compound(c) if c.get("id").and_then(Tag::as_str) == Some(name)),
            );
            let i = i.unwrap_or_else(|| {
                let mut c = Compound::new();
                c.insert("id", name);
                c.insert("base", a.base);
                list.push(Tag::Compound(c));
                list.len() - 1
            });
            if a.modifiers.is_empty() {
                continue;
            }
            // The kind's own modifiers stay; the kept ones replace those with their id.
            if let Some(Tag::Compound(c)) = list.get_mut(i) {
                let mut modifiers = match c.remove("modifiers") {
                    Some(Tag::List(List(l))) => l,
                    _ => Vec::new(),
                };
                for x in &a.modifiers {
                    let same = |t: &Tag| matches!(t, Tag::Compound(m) if m.get("id").and_then(Tag::as_str) == Some(&*x.id));
                    match modifiers.iter().position(same) {
                        Some(j) => modifiers[j] = modifier_tag(x),
                        None => modifiers.push(modifier_tag(x)),
                    }
                }
                c.insert("modifiers", List(modifiers));
            }
        }
        out.insert("attributes", List(list));
    }
}

impl NbtAttributes {
    /// The entry of `attribute`, if the entity has an instance of it.
    pub fn get_mut(&mut self, attribute: Attribute) -> Option<&mut NbtAttribute> {
        self.0.iter_mut().find(|a| a.attribute == attribute)
    }

    /// The `attributes` list of a player (`AttributeMap.pack`), with the current base values.
    pub fn to_list(&self) -> List {
        List(
            self.0
                .iter()
                .map(|a| {
                    let mut c = Compound::new();
                    c.insert("id", a.attribute.name());
                    c.insert("base", a.base);
                    if !a.modifiers.is_empty() {
                        c.insert(
                            "modifiers",
                            List(a.modifiers.iter().map(modifier_tag).collect()),
                        );
                    }
                    Tag::Compound(c)
                })
                .collect(),
        )
    }
}

fn modifier_tag(x: &Modifier) -> Tag {
    let mut c = Compound::new();
    c.insert("id", x.id.to_string());
    c.insert("amount", x.amount);
    if let Some((op, _)) = OPERATIONS.iter().find(|(_, o)| *o == x.operation) {
        c.insert("operation", *op);
    }
    Tag::Compound(c)
}
