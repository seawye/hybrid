//! Value forms of recipe displays and the recipe packets.

use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};

use super::{compound, get_or, kind, typed};
use crate::codec::{Error, Result};
use crate::packets::play::clientbound::{
    PlaceGhostRecipe, RecipeBookAdd, RecipeBookRemove, RecipeBookSettings, StonecutterEntry,
    UpdateRecipes,
};
use crate::recipe_display::{ItemSet, RecipeDisplay, RecipeDisplayEntry, SlotDisplay};
use crate::value::{
    Names, PacketFields, PacketValue, RegistryField, get, put, registry_id, registry_tag,
};

/// An item holder set: `#tag` for a tag, else the list of item names.
impl PacketValue for ItemSet {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        if let Some(tag) = &self.tag {
            return Tag::String(format!("#{tag}"));
        }
        let items = self
            .items
            .iter()
            .map(|&i| registry_tag(names::registry::ITEM, i64::from(i), names));
        Tag::List(List(items.collect()))
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        if let Some(name) = tag.as_str() {
            let name = name.strip_prefix('#').unwrap_or(name);
            return Ok(Self {
                tag: Some(name.into()),
                items: Box::default(),
            });
        }
        let Tag::List(list) = tag else {
            return Err(Error::Invalid("expected an item set"));
        };
        let items = list
            .0
            .iter()
            .map(|t| {
                let id = registry_id(names::registry::ITEM, t, names)?;
                u16::try_from(id).map_err(|_| Error::Invalid("item id"))
            })
            .collect::<Result<Box<[u16]>>>()?;
        Ok(Self::direct(items))
    }
}

/// `{type, ..}`: `empty`, `any_fuel`, `with_any_potion {display}`, `only_with_component
/// {display, component}`, `item {item}`, `item_stack {item}`, `tag {tag}`, `dyed {dye,
/// target}`, `smithing_trim {base, material, pattern}`, `with_remainder {input, remainder}`,
/// `composite {contents}`.
impl PacketValue for SlotDisplay {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let reg = |r: &str, id: i64| registry_tag(r, id, names);
        Tag::Compound(match self {
            Self::Empty => typed("empty"),
            Self::AnyFuel => typed("any_fuel"),
            Self::WithAnyPotion(d) => typed("with_any_potion").with("display", d.to_tag(names)),
            Self::OnlyWithComponent(d, t) => typed("only_with_component")
                .with("display", d.to_tag(names))
                .with(
                    "component",
                    reg(names::registry::DATA_COMPONENT_TYPE, i64::from(*t)),
                ),
            Self::Item(item) => {
                typed("item").with("item", reg(names::registry::ITEM, i64::from(*item)))
            }
            Self::ItemStack(stack) => typed("item_stack").with("item", stack.to_tag(names)),
            Self::Tag(set) => typed("tag").with("tag", set.to_tag(names)),
            Self::Dyed(dye, target) => typed("dyed")
                .with("dye", dye.to_tag(names))
                .with("target", target.to_tag(names)),
            Self::SmithingTrim(base, material, pattern) => typed("smithing_trim")
                .with("base", base.to_tag(names))
                .with("material", material.to_tag(names))
                .with(
                    "pattern",
                    reg(names::registry::TRIM_PATTERN, i64::from(*pattern)),
                ),
            Self::WithRemainder(input, remainder) => typed("with_remainder")
                .with("input", input.to_tag(names))
                .with("remainder", remainder.to_tag(names)),
            Self::Composite(list) => typed("composite").with("contents", list.to_tag(names)),
        })
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let field = |name: &str| {
            c.get(name)
                .ok_or(Error::Invalid("missing slot display field"))
        };
        let slot = |name: &str| {
            field(name)
                .and_then(|t| Self::from_tag(t, names))
                .map(Box::new)
        };
        let reg = |registry: &str, name: &str| registry_id(registry, field(name)?, names);
        Ok(match kind(c)? {
            "empty" => Self::Empty,
            "any_fuel" => Self::AnyFuel,
            "with_any_potion" => Self::WithAnyPotion(slot("display")?),
            "only_with_component" => Self::OnlyWithComponent(
                slot("display")?,
                u16::try_from(reg(names::registry::DATA_COMPONENT_TYPE, "component")?)
                    .map_err(|_| Error::Invalid("component type"))?,
            ),
            "item" => Self::Item(
                u16::try_from(reg(names::registry::ITEM, "item")?)
                    .map_err(|_| Error::Invalid("item id"))?,
            ),
            "item_stack" => Self::ItemStack(get(c, "item", "missing field item", names)?),
            "tag" => Self::Tag(get(c, "tag", "missing field tag", names)?),
            "dyed" => Self::Dyed(slot("dye")?, slot("target")?),
            "smithing_trim" => Self::SmithingTrim(
                slot("base")?,
                slot("material")?,
                u32::try_from(reg(names::registry::TRIM_PATTERN, "pattern")?)
                    .map_err(|_| Error::Invalid("trim pattern id"))?,
            ),
            "with_remainder" => Self::WithRemainder(slot("input")?, slot("remainder")?),
            "composite" => Self::Composite(get(c, "contents", "missing field contents", names)?),
            _ => return Err(Error::Invalid("slot display type")),
        })
    }
}

/// `{type: shapeless | shaped | furnace | stonecutter | smithing, ..}` with the variant's
/// fields.
impl PacketValue for RecipeDisplay {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c;
        match self {
            Self::Shapeless {
                ingredients,
                result,
                station,
            } => {
                c = typed("shapeless");
                put(&mut c, "ingredients", ingredients, names);
                put(&mut c, "result", result, names);
                put(&mut c, "station", station, names);
            }
            Self::Shaped {
                width,
                height,
                ingredients,
                result,
                station,
            } => {
                c = typed("shaped");
                put(&mut c, "width", width, names);
                put(&mut c, "height", height, names);
                put(&mut c, "ingredients", ingredients, names);
                put(&mut c, "result", result, names);
                put(&mut c, "station", station, names);
            }
            Self::Furnace {
                ingredient,
                fuel,
                result,
                station,
                duration,
                experience,
            } => {
                c = typed("furnace");
                put(&mut c, "ingredient", ingredient, names);
                put(&mut c, "fuel", fuel, names);
                put(&mut c, "result", result, names);
                put(&mut c, "station", station, names);
                put(&mut c, "duration", duration, names);
                put(&mut c, "experience", experience, names);
            }
            Self::Stonecutter {
                input,
                result,
                station,
            } => {
                c = typed("stonecutter");
                put(&mut c, "input", input, names);
                put(&mut c, "result", result, names);
                put(&mut c, "station", station, names);
            }
            Self::Smithing {
                template,
                base,
                addition,
                result,
                station,
            } => {
                c = typed("smithing");
                put(&mut c, "template", template, names);
                put(&mut c, "base", base, names);
                put(&mut c, "addition", addition, names);
                put(&mut c, "result", result, names);
                put(&mut c, "station", station, names);
            }
        }
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let slot = |name: &str| get::<SlotDisplay>(c, name, "missing slot display", names);
        let result = || slot("result");
        let station = || slot("station");
        Ok(match kind(c)? {
            "shapeless" => Self::Shapeless {
                ingredients: get(c, "ingredients", "missing field ingredients", names)?,
                result: result()?,
                station: station()?,
            },
            "shaped" => Self::Shaped {
                width: get(c, "width", "missing field width", names)?,
                height: get(c, "height", "missing field height", names)?,
                ingredients: get(c, "ingredients", "missing field ingredients", names)?,
                result: result()?,
                station: station()?,
            },
            "furnace" => Self::Furnace {
                ingredient: slot("ingredient")?,
                fuel: slot("fuel")?,
                result: result()?,
                station: station()?,
                duration: get(c, "duration", "missing field duration", names)?,
                experience: get(c, "experience", "missing field experience", names)?,
            },
            "stonecutter" => Self::Stonecutter {
                input: slot("input")?,
                result: result()?,
                station: station()?,
            },
            "smithing" => Self::Smithing {
                template: slot("template")?,
                base: slot("base")?,
                addition: slot("addition")?,
                result: result()?,
                station: station()?,
            },
            _ => return Err(Error::Invalid("recipe display type")),
        })
    }
}

crate::value_struct!(RecipeDisplayEntry {
    id,
    display,
    group,
    category = names::registry::RECIPE_BOOK_CATEGORY,
    requirements
});
crate::value_struct!(StonecutterEntry { input, result });
crate::value_packet!(RecipeBookRemove { ids });
crate::value_packet!(PlaceGhostRecipe {
    container_id,
    display
});

/// `ClientboundRecipeBookAddPacket` entry flags.
const NOTIFICATION: u8 = 1;
const HIGHLIGHT: u8 = 2;

/// `recipe_book_add`: `{entries: [{..display entry, notification, highlight}], replace}`.
impl PacketFields for RecipeBookAdd {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let entries = self.entries.iter().map(|(entry, flags)| {
            let mut c = match entry.to_tag(names) {
                Tag::Compound(c) => c,
                _ => Compound::new(),
            };
            c.insert(
                "notification",
                Tag::Byte(i8::from(flags & NOTIFICATION != 0)),
            );
            c.insert("highlight", Tag::Byte(i8::from(flags & HIGHLIGHT != 0)));
            Tag::Compound(c)
        });
        Compound::new()
            .with("entries", List(entries.collect()))
            .with("replace", Tag::Byte(i8::from(self.replace)))
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        let Some(Tag::List(list)) = c.get("entries") else {
            return Err(Error::Invalid("missing field entries"));
        };
        let mut entries = Vec::with_capacity(list.0.len());
        for t in &list.0 {
            let e = compound(t)?;
            let mut flags = 0;
            if get_or(e, "notification", false, names)? {
                flags |= NOTIFICATION;
            }
            if get_or(e, "highlight", false, names)? {
                flags |= HIGHLIGHT;
            }
            entries.push((RecipeDisplayEntry::from_tag(t, names)?, flags));
        }
        Ok(Self {
            entries,
            replace: get_or(c, "replace", false, names)?,
        })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

/// `RecipeBookType` in id order.
const BOOK_TYPES: [&str; 4] = ["crafting", "furnace", "blast_furnace", "smoker"];

/// `recipe_book_settings`: `{crafting: {open, filtering}, furnace, blast_furnace, smoker}`.
impl PacketFields for RecipeBookSettings {
    fn to_value(&self, _: Names<'_>) -> Compound {
        let mut c = Compound::new();
        for (name, (open, filtering)) in BOOK_TYPES.iter().zip(self.types) {
            c.insert(
                *name,
                Compound::new()
                    .with("open", Tag::Byte(i8::from(open)))
                    .with("filtering", Tag::Byte(i8::from(filtering))),
            );
        }
        c
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        let mut types = [(false, false); 4];
        for (name, slot) in BOOK_TYPES.iter().zip(&mut types) {
            if let Some(t) = c.get(name) {
                let t = compound(t)?;
                *slot = (
                    get_or(t, "open", false, names)?,
                    get_or(t, "filtering", false, names)?,
                );
            }
        }
        Ok(Self { types })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

/// `update_recipes`: `{item_sets: [{id, items: [item]}], stonecutter: [{input, result}]}`.
impl PacketFields for UpdateRecipes {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let sets = self.item_sets.iter().map(|(id, items)| {
            let mut c = Compound::new().with("id", id.as_str());
            items.put_reg(&mut c, "items", names::registry::ITEM, names);
            Tag::Compound(c)
        });
        let mut c = Compound::new().with("item_sets", List(sets.collect()));
        put(&mut c, "stonecutter", &self.stonecutter, names);
        c
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        let Some(Tag::List(list)) = c.get("item_sets") else {
            return Err(Error::Invalid("missing field item_sets"));
        };
        let item_sets = list
            .0
            .iter()
            .map(|t| {
                let e = compound(t)?;
                Ok((
                    get(e, "id", "missing field id", names)?,
                    Vec::<i32>::get_reg(
                        e,
                        "items",
                        names::registry::ITEM,
                        "missing field items",
                        names,
                    )?,
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            item_sets,
            stonecutter: get(c, "stonecutter", "missing field stonecutter", names)?,
        })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}
