//! `/give`, `/clear`, `/item` and `/enchant` (Vanilla's `GiveCommand`,
//! `ClearInventoryCommands`, `ItemCommands` with its `ItemAccessor`s, `EnchantCommand`), and
//! item stacks from command arguments (`ItemInput`).
//!
//! Players in other worlds than the command's are changed on their world between ticks where
//! the outcome does not depend on their state (`give`); commands that count what they change
//! (`clear`, `item`, `enchant`) see the entities of the command's world only.

use hybrid_base::random::RandomSource as _;
use hybrid_command::error::CommandError;
use hybrid_data::names;

use hybrid_command::{Arg as ErrArg, Args, GameValue, ItemArg};
use hybrid_data::entity::ids as entity_ids;
use hybrid_data::registry::{DATA_COMPONENT_TYPE, ITEM, qualify};
use hybrid_game::entities::Entities;
use hybrid_game::item::{self, ItemStack};
use hybrid_game::level::Level;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::codec::{Encode as _, write_varint};
use hybrid_protocol::components::ids as component_ids;
use hybrid_protocol::components_nbt;
use hybrid_protocol::item::InstalledRegistries;
use hybrid_protocol::text::{Arg, Component, OpaqueNbt};
use hybrid_world::entity::EntityId;

use super::Env;
use super::select;
use super::source::CommandSource;
use super::tracker::Tracker;
use select::Target;

mod filter;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use filter::*;
mod modify;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use modify::*;
mod slots;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use slots::*;

fn missing(name: &str) -> CommandError {
    CommandError::new(
        "command.exception",
        vec![ErrArg::Str(format!("missing argument {name}"))],
    )
}

fn error(key: &'static str, args: Vec<ErrArg>) -> CommandError {
    CommandError::new(key, args)
}

/// What a system that does not exist yet answers (loot item modifiers, slot sources, item
/// component predicates); logged so the cause is not lost behind the generic message.
fn unsupported(what: &str) -> CommandError {
    log::warn!("command failed: {what} is not supported yet");
    error("command.failed", vec![])
}

fn count_int(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

fn targets(
    args: &Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<Vec<Target>, CommandError> {
    let selector = args.selector(name).ok_or_else(|| missing(name))?;
    select::many(env, source, selector)
}

/// Runs `f` on a player's level and entity: now when it is in this world, otherwise on its
/// world between ticks. Returns whether it ran now.
pub fn on_player(
    env: &mut Env<'_>,
    target: &Target,
    f: impl FnOnce(&mut Level, EntityId) + Send + 'static,
) -> bool {
    if let Some((mut level, id)) = env.target_level(target) {
        f(&mut level, id);
        return true;
    }
    let uuid = target.uuid;
    env.frame.run_in_world(target.world, move |world| {
        let level = world.level_mut();
        if let Some(id) = select::find_uuid(&level.entities, uuid) {
            f(level, id);
        }
    });
    false
}

/// `containerMenu.broadcastChanges` of a player.
pub fn sync_inventory(entities: &mut Entities, id: EntityId) {
    hybrid_game::player::sync_inventory(entities, id);
}

// --- Item stacks ------------------------------------------------------------------------------

/// The translation key of an item's default name (`Item.getDescriptionId`).
pub use hybrid_item::item_name::description_id as item_name_key;
pub use hybrid_item::item_name::hover_name;

/// `ItemStack.getDisplayName`: the name in brackets in the rarity colour, showing the item on
/// hover; `components` is the component patch as NBT when known.
pub fn item_display(stack: &ItemStack, components: Option<&Compound>) -> Component {
    hybrid_item::item_name::display_name(
        stack,
        components.map(|c| OpaqueNbt(Tag::Compound(c.clone()))),
    )
}

/// The wire value of a component written in an item argument (`ItemParser.readComponent`: the
/// persistent codec of the component type, see [`components_nbt::from_nbt`]), or the codec's
/// message. Text components are normalised like Vanilla re-encodes them; the ranges of the
/// persistent codecs that the wire form does not check are checked here.
pub fn encode_component(
    name: &str,
    value: &Tag,
    global: &crate::Parts<'_>,
) -> Result<Vec<u8>, String> {
    let shown = |tag: &Tag| hybrid_nbt::snbt::to_sorted_string(tag);
    let malformed = || shown(value);
    // `Codec.INT`: any number, narrowed like `Number.intValue`.
    let number = |tag: &Tag| -> Result<i32, String> {
        let v = tag.as_i64().ok_or_else(|| "Not a number".to_owned())?;
        Ok(u32::try_from(v & 0xFFFF_FFFF).unwrap_or(0).cast_signed())
    };
    // `ExtraCodecs.intRange`, `POSITIVE_INT`, `NON_NEGATIVE_INT`.
    let range = |tag: &Tag, min: i32, max: i32| -> Result<i32, String> {
        let v = number(tag)?;
        if (min..=max).contains(&v) {
            Ok(v)
        } else if max == i32::MAX && min == 1 {
            Err(format!("Value must be positive: {v}"))
        } else if max == i32::MAX && min == 0 {
            Err(format!("Value must be non-negative: {v}"))
        } else {
            Err(format!("Value must be within range [{min};{max}]: {v}"))
        }
    };
    let component = |tag: &Tag| Component::try_from_nbt(tag).map_err(|_| malformed());
    let mut out = Vec::new();
    match name {
        names::data_component_type::MAX_STACK_SIZE => write_varint(&mut out, range(value, 1, 99)?),
        names::data_component_type::MAX_DAMAGE => {
            write_varint(&mut out, range(value, 1, i32::MAX)?);
        }
        names::data_component_type::OMINOUS_BOTTLE_AMPLIFIER => {
            write_varint(&mut out, range(value, 0, 4)?);
        }
        names::data_component_type::DAMAGE | names::data_component_type::REPAIR_COST => {
            write_varint(&mut out, range(value, 0, i32::MAX)?);
        }
        // `Unit.CODEC`: any map.
        names::data_component_type::UNBREAKABLE => {
            if !matches!(value, Tag::Compound(_)) {
                return Err(format!("Not a map: {}", shown(value)));
            }
        }
        // `Codec.BOOL`: a number, true unless its byte value is 0.
        names::data_component_type::ENCHANTMENT_GLINT_OVERRIDE => {
            let v = value.as_i64().ok_or_else(|| "Not a number".to_owned())?;
            out.push(u8::from(v & 0xFF != 0));
        }
        names::data_component_type::CUSTOM_NAME | names::data_component_type::ITEM_NAME => {
            component(value)?.encode(&mut out);
        }
        names::data_component_type::LORE => {
            let Tag::List(lines) = value else {
                return Err(malformed());
            };
            if lines.0.len() > 256 {
                return Err(malformed());
            }
            write_varint(&mut out, count_int(lines.0.len()));
            for line in &lines.0 {
                component(line)?.encode(&mut out);
            }
        }
        names::data_component_type::ENCHANTMENTS
        | names::data_component_type::STORED_ENCHANTMENTS => {
            let Tag::Compound(levels) = value else {
                return Err(format!("Not a map: {}", shown(value)));
            };
            // `Codec.unboundedMap`: the first failing entry, with the whole input.
            let missed = |message: String| format!("{message} missed input: {}", shown(value));
            write_varint(&mut out, count_int(levels.len()));
            let game = global.world.game();
            for (enchantment, level) in levels.iter() {
                let key = qualify(enchantment);
                let id = game
                    .enchantment_id(&key)
                    .and_then(|id| i32::try_from(id).ok())
                    .ok_or_else(|| {
                        missed(format!(
                            "Failed to get element {key} from registry minecraft:enchantment"
                        ))
                    })?;
                write_varint(&mut out, id);
                let level = number(level).map_err(missed)?;
                if !(1..=255).contains(&level) {
                    return Err(missed(format!("Value {level} outside of range [1:255]")));
                }
                write_varint(&mut out, level);
            }
        }
        names::data_component_type::RARITY => {
            let Some(text) = value.as_str() else {
                return Err("Not a string".to_owned());
            };
            let rarity = ["common", "uncommon", "rare", "epic"]
                .iter()
                .position(|r| text == *r)
                .ok_or_else(|| format!("Unknown element name: {text}"))?;
            write_varint(&mut out, count_int(rarity));
        }
        names::data_component_type::CUSTOM_DATA => match value {
            Tag::Compound(_) => {
                hybrid_nbt::write::write_network(value, &mut out).map_err(|_| malformed())?;
            }
            Tag::String(_) => return Err(malformed()),
            _ => {
                return Err(format!(
                    "Failed to parse either. First: Not a compound tag: {}; Second: Not a string",
                    shown(value)
                ));
            }
        },
        _ => {
            let type_id = DATA_COMPONENT_TYPE.id(name).ok_or_else(malformed)?;
            return components_nbt::from_nbt_message(
                type_id,
                value,
                &ServerNames(global.world.game()),
            )
            .map(Vec::from);
        }
    }
    let type_id = DATA_COMPONENT_TYPE.id(name).ok_or_else(malformed)?;
    hybrid_protocol::components::validate(type_id, &out, &ServerNames(global.world.game()))
        .map_err(|_| malformed())?;
    Ok(out)
}

/// The registry names of this server: its enchantments (data packs can add some), the
/// installed registries otherwise. The installed ones are the first server's of the process,
/// which differ from this one's when parity scenarios load other packs.
struct ServerNames(std::sync::Arc<hybrid_gamedata::GameData>);

impl hybrid_protocol::components::Registries for ServerNames {
    fn size(&self, registry: &str) -> Option<usize> {
        if registry == names::registry::ENCHANTMENT {
            return Some(self.0.enchanting.list.len());
        }
        if registry == names::registry::BLOCK_TRANSFORMER {
            return Some(self.0.block_transformers.entries.len());
        }
        hybrid_protocol::components::Registries::size(&InstalledRegistries, registry)
    }

    fn has_tag(&self, registry: &str, tag: &str) -> bool {
        hybrid_protocol::components::Registries::has_tag(&InstalledRegistries, registry, tag)
    }
}

impl components_nbt::RegistryNames for ServerNames {
    fn entry_name(&self, registry: &str, id: usize) -> Option<std::borrow::Cow<'_, str>> {
        if registry == names::registry::ENCHANTMENT {
            return self
                .0
                .enchanting
                .get(u32::try_from(id).ok()?)
                .map(|e| e.name.as_str().into());
        }
        if registry == names::registry::BLOCK_TRANSFORMER {
            return self
                .0
                .block_transformers
                .entries
                .get(id)
                .map(|(name, _)| name.as_str().into());
        }
        InstalledRegistries.entry_name(registry, id)
    }

    fn entry_id(&self, registry: &str, name: &str) -> Option<usize> {
        if registry == names::registry::ENCHANTMENT {
            return self
                .0
                .enchantment_id(name)
                .and_then(|e| usize::try_from(e).ok());
        }
        if registry == names::registry::BLOCK_TRANSFORMER {
            return self.0.block_transformers.id_of(name);
        }
        InstalledRegistries.entry_id(registry, name)
    }
}

/// An item argument (`ItemInput`): a stack of one with its components, and the components as
/// NBT for the hover text.
#[derive(Debug)]
pub struct ItemInput {
    stack: ItemStack,
    components: Option<Compound>,
}

impl ItemInput {
    /// `ItemArgument.getItem`.
    pub fn of(args: &Args, name: &str, env: &Env<'_>) -> Result<ItemInput, CommandError> {
        let Some(GameValue::Item(arg)) = args.game(name) else {
            return Err(missing(name));
        };
        Self::from_arg(arg, env)
    }

    fn from_arg(arg: &ItemArg, env: &Env<'_>) -> Result<ItemInput, CommandError> {
        let item = ITEM.id(&arg.item).ok_or_else(|| {
            error(
                "argument.item.id.invalid",
                vec![ErrArg::Str(arg.item.clone())],
            )
        })?;
        let mut stack = ItemStack::new(item, 1);
        let mut nbt = Compound::new();
        for (component, value) in &arg.components {
            let type_id = DATA_COMPONENT_TYPE
                .id(component)
                .ok_or_else(|| unsupported(&format!("item component {component}")))?;
            if let Some(value) = value {
                let bytes = encode_component(component, value, env.global).map_err(|m| {
                    error(
                        "arguments.item.component.malformed",
                        vec![ErrArg::Str(component.clone()), ErrArg::Str(m)],
                    )
                })?;
                // The hover text shows the decoded value, as Vanilla encodes the patch.
                let names = ServerNames(env.global.world.game());
                let shown = components_nbt::to_nbt(type_id, &bytes, &names)
                    .unwrap_or_else(|_| value.clone());
                stack.set_component(type_id, bytes.into());
                nbt.insert(component.clone(), shown);
            } else {
                stack.remove_component(type_id);
                nbt.insert(format!("!{component}"), Compound::new());
            }
        }
        Ok(ItemInput {
            stack,
            components: (!nbt.is_empty()).then_some(nbt),
        })
    }

    /// `createItemStack(count)`.
    pub fn create(&self, count: i32) -> Result<ItemStack, CommandError> {
        let max = item::max_stack_size(&self.stack);
        if count > max {
            return Err(error(
                "arguments.item.overstacked",
                vec![
                    ErrArg::Str(ITEM.name(self.stack.item).unwrap_or("").to_owned()),
                    ErrArg::Int(max),
                ],
            ));
        }
        // `ItemStack.validateComponents`.
        if max > 1 && effective_component(&self.stack, component_ids::MAX_DAMAGE).is_some() {
            return Err(error(
                "arguments.item.malformed",
                vec![ErrArg::Str(
                    "Item cannot be both damageable and stackable".to_owned(),
                )],
            ));
        }
        Ok(self.stack.with_count(count))
    }

    fn display(&self, stack: &ItemStack) -> Component {
        item_display(stack, self.components.as_ref())
    }
}

// --- give ---------------------------------------------------------------------------------------

/// `LivingEntity.createItemStackToDrop(stack, false, false)` with `setNoPickUpDelay` and the
/// player as the only one to pick it up (`GiveCommand`).
pub fn drop_for(level: &mut Level, id: EntityId, stack: ItemStack) {
    let Some(uuid) = level.entities.store.get(id).map(|e| e.uuid()) else {
        return;
    };
    let drop = hybrid_game::inventory::Drop {
        stack,
        thrown: false,
    };
    if let Some(item) = hybrid_game::player::drop_in_level(level, id, drop)
        && let Some(data) = level.entities.item_mut(item)
    {
        data.pickup_delay = 0;
        data.target = Some(uuid);
    }
}

/// `createItemStackToDrop(stack, false, false)` added to the level: the stack from the
/// player's hand height, thrown where it looks with the player's own random.
fn spawn_drop(level: &mut Level, id: EntityId, stack: ItemStack) -> Option<EntityId> {
    let (pos, rot) = level.entities.store.get(id).map(|e| (e.pos(), e.rot()))?;
    let eye = f64::from(entity_ids::PLAYER.info().eye_height);
    // The player's own random (`createItemStackToDrop`).
    let random = level
        .entities
        .player_mut(id)
        .map(|p| &mut p.survival.random)?;
    let (at, velocity) = hybrid_game::player::throw_motion(pos, eye, rot.y_rot, rot.x_rot, random);
    hybrid_game::block::spawn_item(level, at, stack, velocity, 0, None)
}

/// `GiveCommand.giveItem` for one player: stacks into the inventory, the rest dropped.
pub fn give_to(level: &mut Level, id: EntityId, prototype: &ItemStack, count: i32, max: i32) {
    let mut remaining = count;
    while remaining > 0 {
        let size = max.min(remaining).max(1);
        remaining = remaining.saturating_sub(size);
        let mut stack = prototype.with_count(size);
        let Some(player) = level.entities.player_mut(id) else {
            return;
        };
        let infinite = player.game_mode == hybrid_config::GameMode::Creative;
        let added = player.inventory.add(None, &mut stack, infinite);
        if !(added && stack.is_empty()) {
            drop_for(level, id, stack);
            continue;
        }
        // A fake drop of the prototype for the pickup animation (`makeFakeItem`: never
        // picked up, gone on its next tick), then the pickup sound.
        if let Some(fake) = spawn_drop(level, id, prototype.with_count(1))
            && let Some(data) = level.entities.item_mut(fake)
        {
            data.pickup_delay = i16::MAX;
            data.age = 5999;
        }
        let Some((pos, random)) = level.entities.store.get(id).map(|e| e.pos()).zip(
            level
                .entities
                .player_mut(id)
                .map(|p| &mut p.survival.random),
        ) else {
            continue;
        };
        let pitch = ((random.next_float() - random.next_float()) * 0.7 + 1.0) * 2.0;
        if let Some(sound) =
            hybrid_data::registry::SOUND_EVENT.id(names::sound_event::ENTITY_ITEM_PICKUP)
        {
            // `SoundSource.PLAYERS`.
            level.play_sound(None, pos.x, pos.y, pos.z, sound, 7, 0.2, pitch);
        }
    }
    sync_inventory(&mut level.entities, id);
}

/// `/give <targets> <item> [<count>]`.
pub fn give(args: &Args, source: &CommandSource, env: &mut Env<'_>) -> Result<i32, CommandError> {
    let players = targets(args, "targets", source, env)?;
    let input = ItemInput::of(args, "item", env)?;
    let count = args.int("count").copied().unwrap_or(1);
    let prototype = input.create(1)?;
    let display = input.display(&prototype);
    let max = item::max_stack_size(&prototype);
    let allowed = max.saturating_mul(100);
    if count > allowed {
        return Err(error(
            "commands.give.failed.toomanyitems",
            vec![ErrArg::Int(allowed), ErrArg::Component(Box::new(display))],
        ));
    }
    let mut tracker = Tracker::<Component>::default();
    for player in &players {
        let stack = prototype.clone();
        on_player(env, player, move |level, id| {
            give_to(level, id, &stack, count, max);
        });
        tracker.track(&player.display(env.global), 1);
    }
    // `broadcastChanges` fires `inventory_changed` at once: its awards come before the feedback.
    let global = env.global;
    env.frame
        .settle_advancements(env, super::entities_cmd::dimension_of(global, env.world));
    tracker.feedback(source, env, true, false, None, |one, n, _| match one {
        Some(player) => Component::translatable_args(
            "commands.give.success.single",
            vec![
                Arg::Int(count),
                Arg::from(display),
                Arg::from(player.clone()),
            ],
        ),
        None => Component::translatable_args(
            "commands.give.success.multiple",
            vec![Arg::Int(count), Arg::from(display), Arg::Int(n)],
        ),
    })
}

// --- clear --------------------------------------------------------------------------------------
