//! The `minecraft:sulfur_cube_archetype` registry (`SulfurCubeArchetype`), read from the data
//! packs (with the entries and changes of data packs and plugins).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use serde_json::Value;
use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, ITEM};

use crate::enchant::world::FloatProvider;

/// `items`: an item tag (without `#`) or item ids.
#[derive(Clone, Debug, PartialEq)]
pub enum ArchetypeItems {
    Tag(String),
    Ids(Vec<u16>),
}

/// `contact_damage`.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactDamage {
    pub damage_type: String,
    pub amount: FloatProvider,
    pub attribute_to_source: bool,
}

/// `sound_settings`.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundSettings {
    pub hit: String,
    pub push: String,
    pub push_impulse_threshold: f32,
    /// Seconds.
    pub push_cooldown: f32,
}

impl Default for SoundSettings {
    /// `DEFAULT_SOUND_SETTINGS`.
    fn default() -> Self {
        SoundSettings {
            hit: names::sound_event::ENTITY_SULFUR_CUBE_REGULAR_HIT.to_owned(),
            push: names::sound_event::ENTITY_SULFUR_CUBE_REGULAR_PUSH.to_owned(),
            push_impulse_threshold: 0.2,
            push_cooldown: 0.5,
        }
    }
}

/// One archetype.
#[derive(Clone, Debug, PartialEq)]
pub struct Archetype {
    pub items: ArchetypeItems,
    /// `attribute_modifiers`: the attribute, the operation (0 `add_value`, 1
    /// `add_multiplied_base`, 2 `add_multiplied_total`) and the amount.
    pub modifiers: Vec<(String, u8, f64)>,
    pub buoyant: bool,
    /// `explosion`: power, causes fire, fuse.
    pub explosion: Option<(u8, bool, i32)>,
    pub contact_damage: Option<ContactDamage>,
    /// `knockback_modifiers`: horizontal and vertical power.
    pub knockback: (f32, f32),
    pub sounds: SoundSettings,
}

impl Archetype {
    /// `DIRECT_CODEC`; `None` for an entry it does not accept.
    fn parse(json: &Value) -> Option<Archetype> {
        let f32_of = |v: Option<&Value>| v.and_then(Value::as_f64).map(|n| n as f32);
        let items = match json.get("items")? {
            Value::String(s) => match HolderSetRef::parse(s) {
                HolderSetRef::Tag(tag) => ArchetypeItems::Tag(tag.into_owned()),
                HolderSetRef::Id(id) => ArchetypeItems::Ids(ITEM.id(&id).into_iter().collect()),
            },
            Value::Array(a) => ArchetypeItems::Ids(
                a.iter()
                    .filter_map(|v| v.as_str().and_then(|s| ITEM.id(s)))
                    .collect(),
            ),
            _ => return None,
        };
        let mut modifiers = Vec::new();
        for m in json
            .get("attribute_modifiers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let operation = match m.get("operation")?.as_str()? {
                "add_value" => 0,
                "add_multiplied_base" => 1,
                "add_multiplied_total" => 2,
                _ => return None,
            };
            let attribute = m.get("attribute")?.as_str()?;
            let attribute = attribute.strip_prefix("minecraft:").unwrap_or(attribute);
            modifiers.push((attribute.to_owned(), operation, m.get("amount")?.as_f64()?));
        }
        let explosion = match json.get("explosion") {
            Some(e) => Some((
                u8::try_from(e.get("power")?.as_u64()?).unwrap_or(u8::MAX),
                e.get("causes_fire")?.as_bool()?,
                i32::try_from(e.get("fuse")?.as_i64()?).ok()?,
            )),
            None => None,
        };
        let contact_damage = match json.get("contact_damage") {
            Some(c) => Some(ContactDamage {
                damage_type: c.get("damage_type")?.as_str()?.to_owned(),
                amount: FloatProvider::parse(c.get("amount")?)?,
                attribute_to_source: c.get("attribute_to_source")?.as_bool()?,
            }),
            None => None,
        };
        let k = json.get("knockback_modifiers")?;
        let s = json.get("sound_settings")?;
        let sound = |v: Option<&Value>| match v? {
            Value::String(id) => Some(id.clone()),
            o => o.get("sound_id")?.as_str().map(str::to_owned),
        };
        Some(Archetype {
            items,
            modifiers,
            buoyant: json
                .get("buoyant")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            explosion,
            contact_damage,
            knockback: (
                f32_of(k.get("horizontal_power"))?,
                f32_of(k.get("vertical_power"))?,
            ),
            sounds: SoundSettings {
                hit: sound(s.get("hit_sound"))?,
                push: sound(s.get("push_sound"))?,
                push_impulse_threshold: f32_of(s.get("push_sound_impulse_threshold"))?,
                push_cooldown: f32_of(s.get("push_sound_cooldown"))?,
            },
        })
    }
}

/// The archetypes in registry order.
#[derive(Clone, Debug, Default)]
pub struct Archetypes {
    list: Vec<Archetype>,
}

impl Archetypes {
    /// The registry's entries (id, JSON) in protocol id order; entries it cannot read are left
    /// out with a warning.
    #[must_use]
    pub fn load(entries: &[(String, Value)]) -> Archetypes {
        let list = entries
            .iter()
            .filter_map(|(id, json)| {
                let parsed = Archetype::parse(json);
                if parsed.is_none() {
                    log::warn!("minecraft:sulfur_cube_archetype {id} is not valid; left out");
                }
                parsed
            })
            .collect();
        Archetypes { list }
    }

    #[must_use]
    #[inline]
    pub fn get(&self, index: usize) -> Option<&Archetype> {
        self.list.get(index)
    }

    /// The archetypes with their index.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (usize, &Archetype)> {
        self.list.iter().enumerate()
    }
}
