//! Type-specific sub-predicates of item and entity predicates.

use super::{
    Bounds, CollectionPredicate, EffectView, EnchantmentMatcher, EntityView, ExplosionTest, IdSet,
    ItemPredicate, MobEffectsPredicate, ModifierTest, Res, SubPredicate, World, compounds, object,
    pages_of, string, text_nbt,
};
use serde_json::{Map, Value};
use hybrid_data::names;
use hybrid_data::registry;
use hybrid_item::item::ItemStack;

/// `NbtPredicate.CODEC` (`TagParser.LENIENT_CODEC`): SNBT or the compound itself.
pub(super) fn lenient_nbt(v: &Value) -> Res<hybrid_nbt::Tag> {
    Ok(match v {
        Value::String(s) => hybrid_nbt::snbt::parse_compound(s)
            .map(hybrid_nbt::Tag::Compound)
            .map_err(|e| format!("bad nbt {s}: {e:?}"))?,
        other => hybrid_nbt::json::convert(other),
    })
}

/// The holder of a component in its persistent form: a registry id string (else `None`, e.g.
/// an inline value).
fn holder_name(tag: Option<&hybrid_nbt::Tag>) -> Option<&str> {
    tag.and_then(hybrid_nbt::Tag::as_str)
}

impl SubPredicate {
    pub(super) fn parse(name: &str, v: &Value) -> Res<SubPredicate> {
        let o = || object(v);
        let set = |o: &Map<String, Value>, k: &str| o.get(k).map(IdSet::parse).transpose();
        Ok(match name {
            names::data_component_type::DAMAGE => {
                let o = o()?;
                SubPredicate::Damage {
                    durability: Bounds::field(o, "durability")?,
                    damage: Bounds::field(o, "damage")?,
                }
            }
            names::data_component_type::ENCHANTMENTS
            | names::data_component_type::STORED_ENCHANTMENTS => {
                let Value::Array(entries) = v else {
                    return Err(format!("{name} is not a list"));
                };
                let mut list = Vec::new();
                for e in entries {
                    let e = object(e)?;
                    list.push(EnchantmentMatcher {
                        enchantments: set(e, "enchantments")?,
                        levels: Bounds::field(e, "levels")?,
                    });
                }
                SubPredicate::Enchantments {
                    stored: name == names::data_component_type::STORED_ENCHANTMENTS,
                    list,
                }
            }
            names::data_component_type::POTION_CONTENTS => {
                let o = o()?;
                match o.get("effects") {
                    Some(e) => SubPredicate::PotionEffects(
                        set(o, "potions")?,
                        CollectionPredicate::parse(e, MobEffectsPredicate::parse)?,
                    ),
                    None => SubPredicate::Potions(set(o, "potions")?),
                }
            }
            names::data_component_type::CONTAINER | names::data_component_type::BUNDLE_CONTENTS => {
                SubPredicate::Items {
                    bundle: name == names::data_component_type::BUNDLE_CONTENTS,
                    items: o()?
                        .get("items")
                        .map(|v| CollectionPredicate::parse(v, ItemPredicate::parse))
                        .transpose()?,
                }
            }
            names::data_component_type::CUSTOM_DATA => SubPredicate::CustomData(lenient_nbt(v)?),
            names::data_component_type::JUKEBOX_PLAYABLE => {
                SubPredicate::JukeboxPlayable(set(o()?, "song")?)
            }
            names::data_component_type::TRIM => {
                let o = o()?;
                SubPredicate::Trim {
                    material: set(o, "material")?,
                    pattern: set(o, "pattern")?,
                }
            }
            names::data_component_type::VILLAGER_VARIANT => {
                SubPredicate::VillagerVariant(IdSet::parse(v)?)
            }
            names::data_component_type::FIREWORK_EXPLOSION => {
                SubPredicate::FireworkExplosion(ExplosionTest::parse(v)?)
            }
            names::data_component_type::FIREWORKS => {
                let o = o()?;
                SubPredicate::Fireworks(
                    o.get("explosions")
                        .map(|e| CollectionPredicate::parse(e, ExplosionTest::parse))
                        .transpose()?,
                    Bounds::field(o, "flight_duration")?,
                )
            }
            names::data_component_type::WRITABLE_BOOK_CONTENT => {
                SubPredicate::WritableBook(
                    o()?.get("pages")
                        .map(|p| {
                            CollectionPredicate::parse(p, |e| {
                                Ok(string(object(e)?.get("contents").ok_or("no contents")?)?
                                    .to_owned())
                            })
                        })
                        .transpose()?,
                )
            }
            names::data_component_type::WRITTEN_BOOK_CONTENT => {
                let o = o()?;
                SubPredicate::WrittenBook {
                    pages: o
                        .get("pages")
                        .map(|p| {
                            CollectionPredicate::parse(p, |e| {
                                Ok(text_nbt(&hybrid_item::item_nbt::json_to_nbt(
                                    object(e)?.get("contents").ok_or("no contents")?,
                                )))
                            })
                        })
                        .transpose()?,
                    author: o.get("author").map(string).transpose()?.map(str::to_owned),
                    title: o.get("title").map(string).transpose()?.map(str::to_owned),
                    generation: Bounds::field(o, "generation")?,
                    resolved: o.get("resolved").and_then(Value::as_bool),
                }
            }
            names::data_component_type::ATTRIBUTE_MODIFIERS => SubPredicate::AttributeModifiers(
                o()?.get("modifiers")
                    .map(|m| CollectionPredicate::parse(m, ModifierTest::parse))
                    .transpose()?,
            ),
            other => match hybrid_protocol::components_nbt::type_by_name(other) {
                Some(t) => SubPredicate::Present(t),
                None => return Err(format!("unknown item sub-predicate {other}")),
            },
        })
    }

    /// `matches(entity)`: an entity has only the components [`EntityView::component`] knows;
    /// item-only predicates need a component it never has.
    pub(super) fn matches_entity(&self, e: &EntityView<'_>, world: &dyn World) -> bool {
        match self {
            SubPredicate::CustomData(expected) => e
                .component(names::data_component_type::CUSTOM_DATA)
                .is_some_and(|actual| hybrid_item::item_nbt::compare_nbt(expected, &actual)),
            SubPredicate::VillagerVariant(types) => holder_name(
                e.component(names::data_component_type::VILLAGER_VARIANT)
                    .as_ref(),
            )
            .is_some_and(|n| types.contains(names::registry::VILLAGER_TYPE, n, world)),
            SubPredicate::Present(t) => hybrid_data::registry::DATA_COMPONENT_TYPE
                .name(*t)
                .is_some_and(|n| e.component(n).is_some()),
            _ => false,
        }
    }

    /// `matches(components)`: single component predicates need their component.
    pub(super) fn matches(
        &self,
        game_data: Option<&crate::GameData>,
        stack: &ItemStack,
        world: &dyn World,
    ) -> bool {
        use hybrid_item::item_nbt::{component_to_nbt, effective_component};
        use hybrid_protocol::components::ids;
        let nbt = |t: u16| effective_component(stack, t).and_then(|v| component_to_nbt(t, &v));
        match self {
            SubPredicate::Damage { durability, damage } => {
                let Some(d) = effective_component(stack, ids::DAMAGE)
                    .and_then(|v| hybrid_protocol::codec::Reader::new(&v).varint().ok())
                else {
                    return false;
                };
                let max = hybrid_item::item::max_damage(stack);
                durability.matches(f64::from(max) - f64::from(d)) && damage.matches(f64::from(d))
            }
            SubPredicate::Enchantments { stored, list } => {
                let t = if *stored {
                    ids::STORED_ENCHANTMENTS
                } else {
                    ids::ENCHANTMENTS
                };
                if effective_component(stack, t).is_none() {
                    return false;
                }
                let present = if *stored {
                    hybrid_item::item::stored_enchantments(stack)
                } else {
                    hybrid_item::item::enchantments(stack)
                };
                list.iter()
                    .all(|m| m.contained_in(game_data, &present, world))
            }
            SubPredicate::Potions(potions) => {
                let Some(contents) = effective_component(stack, ids::POTION_CONTENTS)
                    .and_then(|v| hybrid_item::effect::potion::PotionContents::decode(&v))
                else {
                    return false;
                };
                potions.as_ref().is_none_or(|set| {
                    contents
                        .potion
                        .and_then(|p| registry::POTION.name(p))
                        .is_some_and(|n| set.contains(names::registry::POTION, n, world))
                })
            }
            SubPredicate::CustomData(expected) => {
                // `CustomData.EMPTY` without the component.
                let actual = registry::DATA_COMPONENT_TYPE
                    .id(names::data_component_type::CUSTOM_DATA)
                    .and_then(nbt)
                    .unwrap_or_else(
                        || hybrid_nbt::Tag::Compound(hybrid_nbt::Compound::new()),
                    );
                hybrid_item::item_nbt::compare_nbt(expected, &actual)
            }
            SubPredicate::JukeboxPlayable(songs) => {
                if !crate::jukebox_song::is_playable(stack) {
                    return false;
                }
                songs.as_ref().is_none_or(|set| {
                    let data = game_data;
                    crate::jukebox_song::song_of(game_data, stack)
                        .and_then(|id| {
                            let d = data.as_ref()?;
                            Some(d.jukebox_songs.get(usize::try_from(id).ok()?)?.name.clone())
                        })
                        .is_some_and(|n| set.contains(names::registry::JUKEBOX_SONG, &n, world))
                })
            }
            SubPredicate::Trim { material, pattern } => {
                let Some(hybrid_nbt::Tag::Compound(trim)) = nbt(ids::TRIM) else {
                    return false;
                };
                let holder_in = |set: &Option<IdSet>, key: &str, registry: &str| {
                    set.as_ref().is_none_or(|set| {
                        holder_name(trim.get(key)).is_some_and(|n| set.contains(registry, n, world))
                    })
                };
                holder_in(material, "material", names::registry::TRIM_MATERIAL)
                    && holder_in(pattern, "pattern", names::registry::TRIM_PATTERN)
            }
            SubPredicate::VillagerVariant(types) => {
                let Some(t) =
                    registry::DATA_COMPONENT_TYPE.id(names::data_component_type::VILLAGER_VARIANT)
                else {
                    return false;
                };
                holder_name(nbt(t).as_ref())
                    .is_some_and(|n| types.contains(names::registry::VILLAGER_TYPE, n, world))
            }
            SubPredicate::Present(t) => effective_component(stack, *t).is_some(),
            SubPredicate::Unsupported => false,
            _ => self.matches_contents(game_data, stack, world),
        }
    }

    /// `matches(components)` for the predicates on contents (potion effects, fireworks, books,
    /// modifiers, containers); the others are handled by `matches`.
    fn matches_contents(
        &self,
        data: Option<&crate::GameData>,
        stack: &ItemStack,
        world: &dyn World,
    ) -> bool {
        use hybrid_item::item_nbt::{component_to_nbt, effective_component};
        use hybrid_protocol::components::ids;
        let nbt = |t: u16| effective_component(stack, t).and_then(|v| component_to_nbt(t, &v));
        match self {
            SubPredicate::PotionEffects(potions, effects) => {
                let Some(contents) = effective_component(stack, ids::POTION_CONTENTS)
                    .and_then(|v| hybrid_item::effect::potion::PotionContents::decode(&v))
                else {
                    return false;
                };
                // `PotionsPredicate.matches`: a set of potions needs a potion in it.
                let potion_ok = potions.as_ref().is_none_or(|set| {
                    contents
                        .potion
                        .and_then(|p| registry::POTION.name(p))
                        .is_some_and(|n| set.contains(names::registry::POTION, n, world))
                });
                let all: Vec<EffectView> = contents
                    .all_effects()
                    .iter()
                    .map(|e| EffectView {
                        effect: e.effect,
                        amplifier: i32::from(e.amplifier),
                        duration: e.duration,
                        ambient: e.ambient,
                        visible: e.visible,
                    })
                    .collect();
                potion_ok && effects.test(&all, super::MobEffectsPredicate::test)
            }
            SubPredicate::FireworkExplosion(test) => {
                matches!(nbt(ids::FIREWORK_EXPLOSION), Some(hybrid_nbt::Tag::Compound(c)) if test.test(&c))
            }
            SubPredicate::Fireworks(explosions, flight) => {
                let Some(hybrid_nbt::Tag::Compound(c)) = nbt(ids::FIREWORKS) else {
                    return false;
                };
                let list = compounds(c.get("explosions"));
                let duration = c
                    .get("flight_duration")
                    .and_then(hybrid_nbt::Tag::as_i64)
                    .and_then(|v| i32::try_from(v).ok())
                    .map_or(0.0, f64::from);
                explosions
                    .as_ref()
                    .is_none_or(|e| e.test(&list, super::ExplosionTest::test))
                    && flight.matches(duration)
            }
            SubPredicate::WritableBook(pages) => {
                let Some(hybrid_nbt::Tag::Compound(c)) = nbt(ids::WRITABLE_BOOK_CONTENT) else {
                    return false;
                };
                let raw: Vec<String> = pages_of(c.get("pages"))
                    .into_iter()
                    .filter_map(|t| t.as_str().map(str::to_owned))
                    .collect();
                pages
                    .as_ref()
                    .is_none_or(|p| p.test(&raw, |want, have| want == have))
            }
            SubPredicate::WrittenBook {
                pages,
                author,
                title,
                generation,
                resolved,
            } => {
                let Some(hybrid_nbt::Tag::Compound(c)) = nbt(ids::WRITTEN_BOOK_CONTENT) else {
                    return false;
                };
                let str_of = |k: &str| c.get(k).and_then(hybrid_nbt::Tag::as_str);
                let title_raw = pages_of(
                    c.get("title")
                        .map(|t| hybrid_nbt::Tag::List(hybrid_nbt::List(vec![t.clone()])))
                        .as_ref(),
                )
                .into_iter()
                .next();
                let raw: Vec<hybrid_nbt::Tag> =
                    pages_of(c.get("pages")).iter().map(text_nbt).collect();
                author
                    .as_deref()
                    .is_none_or(|a| str_of("author") == Some(a))
                    && title.as_deref().is_none_or(|t| {
                        title_raw.as_ref().and_then(hybrid_nbt::Tag::as_str) == Some(t)
                    })
                    && generation.matches(
                        c.get("generation")
                            .and_then(hybrid_nbt::Tag::as_i64)
                            .and_then(|v| i32::try_from(v).ok())
                            .map_or(0.0, f64::from),
                    )
                    && resolved.is_none_or(|r| {
                        (c.get("resolved")
                            .and_then(hybrid_nbt::Tag::as_i64)
                            .unwrap_or(0)
                            != 0)
                            == r
                    })
                    && pages
                        .as_ref()
                        .is_none_or(|p| p.test(&raw, |want, have| want == have))
            }
            SubPredicate::AttributeModifiers(modifiers) => {
                let Some(list) = nbt(ids::ATTRIBUTE_MODIFIERS) else {
                    return false;
                };
                let entries = compounds(Some(&list));
                modifiers
                    .as_ref()
                    .is_none_or(|m| m.test(&entries, |t, e| t.test(e, world)))
            }
            SubPredicate::Items { bundle, items } => {
                let list = if *bundle {
                    if effective_component(stack, ids::BUNDLE_CONTENTS).is_none() {
                        return false;
                    }
                    hybrid_item::bundle::items(stack).unwrap_or_default()
                } else {
                    let Some(v) = effective_component(stack, ids::CONTAINER) else {
                        return false;
                    };
                    hybrid_protocol::item::decode_container_contents(&v)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect()
                };
                items
                    .as_ref()
                    .is_none_or(|c| c.test(&list, |p, s| p.test(data, s, world)))
            }
            SubPredicate::Damage { .. } | SubPredicate::Enchantments { .. } => false,
            SubPredicate::Potions(_) | SubPredicate::CustomData(_) => false,
            SubPredicate::JukeboxPlayable(_) | SubPredicate::Trim { .. } => false,
            SubPredicate::VillagerVariant(_) | SubPredicate::Present(_) => false,
            SubPredicate::Unsupported => false,
        }
    }
}
