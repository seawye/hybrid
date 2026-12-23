//! `/item` and `/enchant`.

use super::super::Env;
use super::super::loot_cmd;
use super::super::select;
use super::super::source::CommandSource;
use super::super::tracker::Tracker;
use super::{
    EntitySlot, Known, Provider, SlotsArg, block_container, count_int, entity_slot, error,
    hover_name, is_block, item_block, item_entities, item_with_source, missing, slot_get,
    slot_range, slot_set, slots_arg, source_items, sync_inventory,
};
use crate::syntax::ItemOp;
use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Args};
use hybrid_data::names;
use hybrid_data::registry::{DATA_COMPONENT_TYPE, ITEM};
use hybrid_protocol::codec::{Reader, write_varint};
use hybrid_protocol::components::ids as component_ids;
use hybrid_protocol::text::{Arg, Color, Component, NamedColor};
use select::Target;

/// `/item (replace|fill|override|modify) ...`.
pub fn item(
    op: ItemOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    if let SlotsArg::Source(name, src) = slots_arg(args, "slots", env)? {
        return item_with_source(op, name.as_deref(), &src, args, source, env);
    }
    let block_target = is_block(args, "target");
    if op == ItemOp::Modify && block_target {
        return item_block(op, None, None, args, source, env);
    }
    if op == ItemOp::Modify {
        let targets = item_entities(args, "target", source, env)?;
        let (slots_name, slots) = slot_range(args, "slots")?;
        return modify_items(&targets, &slots_name, &slots, args, source, env);
    }
    if block_target {
        // The target must be a container before the source is read.
        block_container(args, "target", source, env, true)?;
    }
    let (items, known) = source_items(args, source, env)?;
    let mut provider = Provider {
        items,
        index: 0,
        op,
    };
    if block_target {
        return item_block(op, Some(provider), known, args, source, env);
    }
    let targets = item_entities(args, "target", source, env)?;
    let (slots_name, slots) = slot_range(args, "slots")?;
    let mut selected = 0usize;
    let mut tracker = Tracker::<Component>::default();
    for target in &targets {
        let display = target.display(env.global);
        let Some((mut level, id)) = env.target_level(target) else {
            continue;
        };
        let level = &mut *level;
        provider.index = 0;
        let here: Vec<EntitySlot> = slots
            .iter()
            .filter_map(|&i| entity_slot(&level.entities, id, i))
            .collect();
        let mut changed = 0i32;
        for slot in here {
            if !provider.has_next() {
                break;
            }
            selected = selected.saturating_add(1);
            if slot_set(level, id, slot, provider.next()) {
                changed = changed.saturating_add(1);
            }
        }
        if changed > 0 {
            sync_inventory(&mut level.entities, id);
        }
        tracker.track(&display, changed);
    }
    if selected == 0 {
        return Err(error(
            "commands.item.target.no_such_slot",
            vec![ErrArg::Str(slots_name)],
        ));
    }
    replace_feedback(&tracker, known, source, env)
}

/// The feedback of `/item replace|fill|override` on entities.
pub fn replace_feedback(
    tracker: &Tracker<Component>,
    known: Option<Known>,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<i32, CommandError> {
    match known {
        Some(item) => tracker.feedback(
            source,
            env,
            true,
            false,
            Some(error(
                "commands.item.target.failed.known_item",
                vec![ErrArg::Str(item.text.clone())],
            )),
            |one, n, total| match one {
                Some(entity) => Component::translatable_args(
                    "commands.item.entity.replace.success.single.known_item",
                    vec![
                        Arg::Int(total),
                        Arg::from(entity.clone()),
                        Arg::from(item.display.clone()),
                    ],
                ),
                None => Component::translatable_args(
                    "commands.item.entity.replace.success.multiple.known_item",
                    vec![Arg::Int(n), Arg::from(item.display.clone())],
                ),
            },
        ),
        None => tracker.feedback(
            source,
            env,
            true,
            false,
            Some(error("commands.item.target.failed", vec![])),
            |one, n, total| match one {
                Some(entity) => Component::translatable_args(
                    "commands.item.entity.replace.success.single",
                    vec![Arg::Int(total), Arg::from(entity.clone())],
                ),
                None => Component::translatable_args(
                    "commands.item.entity.replace.success.multiple",
                    vec![Arg::Int(n)],
                ),
            },
        ),
    }
}

/// `ItemCommands.modifyItems` on entities: the modifier on every non-empty selected slot.
fn modify_items(
    targets: &[Target],
    slots_name: &str,
    slots: &[i32],
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let modifier = loot_cmd::resource_or_inline(args, "modifier")?;
    let mut selected = 0usize;
    let mut tracker = Tracker::<Component>::default();
    for target in targets {
        let Some(id) = target.entity else {
            continue;
        };
        let here: Vec<EntitySlot> = slots
            .iter()
            .filter_map(|&i| entity_slot(&env.level.entities, id, i))
            .collect();
        let mut changed = 0i32;
        for slot in here {
            let stack = slot_get(&env.level.entities, id, slot);
            if stack.is_empty() {
                continue;
            }
            selected = selected.saturating_add(1);
            let result = loot_cmd::apply_modifier(env, source, &modifier, &stack)?;
            if slot_set(env.level, id, slot, result) {
                changed = changed.saturating_add(1);
            }
        }
        if changed > 0 {
            sync_inventory(&mut env.level.entities, id);
        }
        tracker.track(&target.display(env.global), changed);
    }
    if selected == 0 {
        return Err(error(
            "commands.item.target.no_such_slot",
            vec![ErrArg::Str(slots_name.to_owned())],
        ));
    }
    tracker.feedback(
        source,
        env,
        true,
        false,
        Some(error("commands.item.target.failed", vec![])),
        |one, n, total| match one {
            Some(entity) => Component::translatable_args(
                "commands.item.entity.modify.success.single",
                vec![Arg::Int(total), Arg::from(entity.clone())],
            ),
            None => Component::translatable_args(
                "commands.item.entity.modify.success.multiple",
                vec![Arg::Int(n)],
            ),
        },
    )
}

// --- enchant ------------------------------------------------------------------------------------

/// Enchantments of an `ItemEnchantments` wire value: `(id, level)`.
fn read_enchantments(data: &[u8]) -> Vec<(u32, i32)> {
    let mut r = Reader::new(data);
    let mut out = Vec::new();
    let Ok(n) = r.varint() else {
        return out;
    };
    for _ in 0..n.clamp(0, 256) {
        let (Ok(id), Ok(level)) = (r.varint(), r.varint()) else {
            break;
        };
        if let Ok(id) = u32::try_from(id) {
            out.push((id, level));
        }
    }
    out
}

/// `Enchantment.getFullname`: the description in red (curses) or gray, with the level.
fn full_name(
    env: &Env<'_>,
    name: &str,
    description: &Component,
    max_level: i32,
    level: i32,
) -> Component {
    let curse = env.global.systems.game.in_tag(
        names::registry::ENCHANTMENT,
        hybrid_data::tags::enchantment::CURSE.name(),
        name,
    );
    let mut out = description.clone();
    if out.style.color.is_none() {
        out.style.color = Some(Color::Named(if curse {
            NamedColor::Red
        } else {
            NamedColor::Gray
        }));
    }
    if level != 1 || max_level != 1 {
        out = out
            .append(Component::text(" "))
            .append(Component::translatable(
                format!("enchantment.level.{level}"),
                vec![],
            ));
    }
    out
}

/// `/enchant <targets> <enchantment> [<level>]`.
pub fn enchant(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let selector = args.selector("targets").ok_or_else(|| missing("targets"))?;
    let targets = select::many(env, source, selector)?;
    let name = args
        .identifier("enchantment")
        .ok_or_else(|| missing("enchantment"))?
        .clone();
    let game = env.global.world.game();
    let Some((id, info)) = game
        .enchantment_id(&name)
        .and_then(|id| Some((id, game.enchanting.get(id)?)))
    else {
        return Err(error(
            "argument.resource.not_found",
            vec![
                ErrArg::Str(name),
                ErrArg::Str(names::menu::ENCHANTMENT.to_owned()),
            ],
        ));
    };
    let level = args.int("level").copied().unwrap_or(1);
    if level > info.max_level {
        return Err(error(
            "commands.enchant.failed.level",
            vec![ErrArg::Int(level), ErrArg::Int(info.max_level)],
        ));
    }
    let single = targets.len() == 1;
    let book = ITEM.id(names::item::ENCHANTED_BOOK);
    let stored = DATA_COMPONENT_TYPE.id(names::data_component_type::STORED_ENCHANTMENTS);
    let mut tracker = Tracker::<Component>::default();
    for target in &targets {
        let display = target.display(env.global);
        if target.kind.info().attributes.is_empty() {
            if single {
                return Err(error(
                    "commands.enchant.failed.entity",
                    vec![ErrArg::Str(display.plain())],
                ));
            }
            continue;
        }
        // Only players of the worlds at hand hold items.
        let Some((mut world, player_id)) = env.target_level(target) else {
            continue;
        };
        let entities = &mut world.entities;
        let Some(player) = entities.player_mut(player_id) else {
            if single {
                return Err(error(
                    "commands.enchant.failed.itemless",
                    vec![ErrArg::Str(display.plain())],
                ));
            }
            continue;
        };
        let Some(stack) = player
            .inventory
            .selected_item_mut()
            .filter(|s| !s.is_empty())
        else {
            if single {
                return Err(error(
                    "commands.enchant.failed.itemless",
                    vec![ErrArg::Str(display.plain())],
                ));
            }
            continue;
        };
        let component = if Some(stack.item) == book {
            stored.unwrap_or(component_ids::ENCHANTMENTS)
        } else {
            component_ids::ENCHANTMENTS
        };
        let existing = stack
            .component(component)
            .map(read_enchantments)
            .unwrap_or_default();
        // `EnchantmentHelper.isEnchantmentCompatible` and `canEnchant`.
        let compatible = existing
            .iter()
            .all(|&(other, _)| game.enchanting.compatible(other, id));
        if !game.enchanting.can_enchant(id, stack) || !compatible {
            if single {
                return Err(error(
                    "commands.enchant.failed.incompatible",
                    vec![ErrArg::Str(hover_name(stack).plain())],
                ));
            }
            continue;
        }
        let removed = stack.patch().is_some_and(|p| p.is_removed(component));
        if level > 0 && !removed {
            let mut levels = existing;
            levels.push((id, level.min(255)));
            let mut bytes = Vec::new();
            write_varint(&mut bytes, count_int(levels.len()));
            for (e, l) in levels {
                write_varint(&mut bytes, i32::try_from(e).unwrap_or(0));
                write_varint(&mut bytes, l);
            }
            stack.set_component(component, bytes.into());
        }
        sync_inventory(entities, player_id);
        tracker.track(&display, 1);
    }
    let description = info
        .description
        .clone()
        .unwrap_or_else(|| Component::text(""));
    let full = full_name(env, &name, &description, info.max_level, level);
    tracker.feedback(
        source,
        env,
        true,
        false,
        Some(error("commands.enchant.failed", vec![])),
        |one, n, _| match one {
            Some(entity) => Component::translatable_args(
                "commands.enchant.success.single",
                vec![Arg::from(full), Arg::from(entity.clone())],
            ),
            None => Component::translatable_args(
                "commands.enchant.success.multiple",
                vec![Arg::from(full), Arg::Int(n)],
            ),
        },
    )
}
