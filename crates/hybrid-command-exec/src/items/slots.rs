//! Entity and block slots, and the item sources of `/item` and `/loot`.

use super::super::Env;
use super::super::source::CommandSource;
use super::super::tracker::Tracker;
use super::super::{exec, loot_cmd, slot_source};
use super::super::{execute, select};
use super::{ItemInput, error, missing, replace_feedback, targets, unsupported};
use crate::syntax::ItemOp;
use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, ArgValue, Args, GameValue, SlotSourceArg};
use hybrid_data::entity::ids as entity_ids;
use hybrid_data::item::ItemId;
use hybrid_game::block::ContainerRef;
use hybrid_game::entities::Entities;
use hybrid_game::equip::MobEquipped;
use hybrid_game::inventory::{BODY, OFFHAND, PlayerInventory, SADDLE};
use hybrid_game::item::{self, EquipmentSlot, ItemStack};
use hybrid_game::level::Level;
use hybrid_protocol::text::{Arg, Component};
use hybrid_world::entity::EntityId;
use select::Target;

/// A slot of an entity (`SlotProvider.getSlot`): player inventory indices 0–42, the ender
/// chest, the cursor, the crafting grid, or the stack of an item entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntitySlot {
    Inventory(usize),
    EnderChest(usize),
    Cursor,
    Craft(usize),
    ItemEntity,
    /// An equipment slot of a mob (`LivingEntity.getSlot`).
    Equipment(EquipmentSlot),
    /// The item of an item frame (`ItemFrame.getSlot(0)`).
    Frame,
    /// A slot of a mob's inventory (`getSlot(300 + i)` of villagers, wandering traders and
    /// pillagers).
    MobInventory(usize),
    /// A slot of a mount's chest (`getSlot(500 + i)` of donkeys, mules and llamas).
    MountChest(usize),
}

/// The slot `index` of an entity, if it has it.
pub fn entity_slot(entities: &Entities, id: EntityId, index: i32) -> Option<EntitySlot> {
    let kind = entities.store.get(id)?.kind();
    if kind == entity_ids::ITEM {
        return (index == 0).then_some(EntitySlot::ItemEntity);
    }
    if hybrid_game::decoration::held_item(entities, id).is_some() {
        return (index == 0).then_some(EntitySlot::Frame);
    }
    if let Some(m) = entities.mob(id) {
        // `SimpleContainer.getSlot(slot - 300)` of the inventory carriers.
        if let Some(i) = index.checked_sub(300).and_then(|i| usize::try_from(i).ok())
            && hybrid_game::mob::inventory(m).is_some_and(|inv| i < inv.len())
        {
            return Some(EntitySlot::MobInventory(i));
        }
        if let Some(i) = index.checked_sub(500).and_then(|i| usize::try_from(i).ok())
            && hybrid_game::menu::mount_chest(m, i).is_some()
        {
            return Some(EntitySlot::MountChest(i));
        }
        // `LivingEntity.getEquipmentSlot(slot)`.
        return Some(EntitySlot::Equipment(match index {
            98 => EquipmentSlot::MainHand,
            99 => EquipmentSlot::OffHand,
            100 => EquipmentSlot::Feet,
            101 => EquipmentSlot::Legs,
            102 => EquipmentSlot::Chest,
            103 => EquipmentSlot::Head,
            105 => EquipmentSlot::Body,
            106 => EquipmentSlot::Saddle,
            _ => return None,
        }));
    }
    player_slot(&entities.player(id)?.inventory, index)
}

/// The slot `index` of a player's inventory, if it has it.
pub fn player_slot(inventory: &PlayerInventory, index: i32) -> Option<EntitySlot> {
    let at = |base: i32| usize::try_from(index.saturating_sub(base)).ok();
    Some(match index {
        0..=35 => EntitySlot::Inventory(at(0)?),
        98 => EntitySlot::Inventory(inventory.selected),
        99 => EntitySlot::Inventory(OFFHAND),
        100..=103 => EntitySlot::Inventory(at(100)?.saturating_add(36)),
        105 => EntitySlot::Inventory(BODY),
        106 => EntitySlot::Inventory(SADDLE),
        200..=226 => EntitySlot::EnderChest(at(200)?),
        499 => EntitySlot::Cursor,
        500..=503 => EntitySlot::Craft(at(500)?),
        _ => return None,
    })
}

/// The stack in a slot of an entity (`SlotAccess.get`).
pub fn slot_get(entities: &Entities, id: EntityId, slot: EntitySlot) -> ItemStack {
    let stack = match slot {
        EntitySlot::ItemEntity => entities.item(id).map(|i| &*i.stack),
        EntitySlot::Inventory(_)
        | EntitySlot::EnderChest(_)
        | EntitySlot::Cursor
        | EntitySlot::Craft(_) => {
            return entities
                .player(id)
                .map(|p| player_slot_get(&p.inventory, slot))
                .unwrap_or_default();
        }
        EntitySlot::Equipment(e) => entities.mob(id).map(|m| m.equipment.get(e)),
        EntitySlot::Frame => hybrid_game::decoration::held_item(entities, id),
        EntitySlot::MobInventory(i) => entities
            .mob(id)
            .and_then(|m| hybrid_game::mob::inventory(m)?.get(i)),
        EntitySlot::MountChest(i) => entities
            .mob(id)
            .and_then(|m| hybrid_game::menu::mount_chest(m, i)),
    };
    stack.cloned().unwrap_or_default()
}

/// `SlotAccess.set`: armour slots below the head take only their own armour; a player's
/// equipment slot set through `setItemSlot` runs `onEquipItem` ([`hybrid_game::equip`]).
pub fn slot_set(level: &mut Level, id: EntityId, slot: EntitySlot, stack: ItemStack) -> bool {
    slot_set_with(level, id, slot, stack, true)
}

/// [`slot_set`] of the slot's own stack edited in place (Vanilla's `contents` slot sources
/// change the live stack), so the armour restriction does not apply.
pub fn slot_set_in_place(
    level: &mut Level,
    id: EntityId,
    slot: EntitySlot,
    stack: ItemStack,
) -> bool {
    slot_set_with(level, id, slot, stack, false)
}

fn slot_set_with(
    level: &mut Level,
    id: EntityId,
    slot: EntitySlot,
    stack: ItemStack,
    armour_only: bool,
) -> bool {
    let equipment = equipment_slot(slot).filter(|_| level.entities.player(id).is_some());
    let old = equipment.map(|_| slot_get(&level.entities, id, slot));
    let new = equipment.map(|_| stack.clone());
    if !slot_put(level, id, slot, stack, armour_only) {
        return false;
    }
    if let (Some(e), Some(old), Some(new)) = (equipment, old, new) {
        hybrid_game::equip::player_on_equip(level, id, e, &old, &new);
    }
    true
}

/// The equipment slot `setItemSlot` sets for a player's inventory slot: armour and off hand
/// (the main hand is the selected inventory slot, set as such).
fn equipment_slot(slot: EntitySlot) -> Option<EquipmentSlot> {
    Some(match slot {
        EntitySlot::Inventory(36) => EquipmentSlot::Feet,
        EntitySlot::Inventory(37) => EquipmentSlot::Legs,
        EntitySlot::Inventory(38) => EquipmentSlot::Chest,
        EntitySlot::Inventory(39) => EquipmentSlot::Head,
        EntitySlot::Inventory(OFFHAND) => EquipmentSlot::OffHand,
        _ => return None,
    })
}

/// Puts a stack into a slot; `armour_only`: armour slots below the head take only their own
/// armour (`/item`), else any stack (plugins, as `setItemSlot` takes any). A mob's equipment
/// slot is set with `setItemSlot` ([`hybrid_game::equip::mob_set_item_slot`]).
pub fn slot_put(
    level: &mut Level,
    id: EntityId,
    slot: EntitySlot,
    stack: ItemStack,
    armour_only: bool,
) -> bool {
    slot_write(level, id, slot, stack, armour_only)
        .map(|e| e.emit(level, id))
        .is_some()
}

/// [`slot_put`] that leaves the equip sound and game event of a mob's equipment slot to the
/// caller, to emit once it holds no lock; `None` when the slot refuses the stack.
pub fn slot_write(
    level: &mut Level,
    id: EntityId,
    slot: EntitySlot,
    stack: ItemStack,
    armour_only: bool,
) -> Option<MobEquipped> {
    let level_data = level.game_data_arc().cloned();
    let entities = &mut level.entities;
    if let EntitySlot::ItemEntity = slot {
        return written(entities.item_mut(id).is_some_and(|i| {
            *i.stack = stack;
            true
        }));
    }
    if let EntitySlot::Frame = slot {
        return written(hybrid_game::decoration::set_frame_item(
            level_data.as_deref(),
            entities,
            id,
            &stack,
        ));
    }
    if let EntitySlot::MobInventory(i) = slot {
        return written(
            entities
                .mob_mut(id)
                .and_then(|m| hybrid_game::mob::inventory_mut(m)?.get_mut(i))
                .is_some_and(|s| {
                    *s = stack;
                    true
                }),
        );
    }
    if let EntitySlot::MountChest(i) = slot {
        return written(
            entities
                .mob_mut(id)
                .and_then(|m| hybrid_game::menu::mount_chest_mut(m, i))
                .is_some_and(|s| {
                    *s = stack;
                    true
                }),
        );
    }
    if let EntitySlot::Equipment(e) = slot {
        // `createEquipmentSlotAccess`: below the head only items the mob would equip in that
        // slot (`getEquipmentSlotForItem`: the item's slot, if the mob can use it).
        let any = matches!(
            e,
            EquipmentSlot::Head | EquipmentSlot::MainHand | EquipmentSlot::OffHand
        );
        let usable = entities.mob(id).is_none_or(|m| {
            if hybrid_game::decoration::is_stand(m.kind) {
                hybrid_game::decoration::can_use_slot(m, e)
            } else {
                hybrid_game::mob::can_use_slot(m, e)
            }
        });
        let fits = || usable && item::equippable_slot(&stack) == Some(e);
        if armour_only && !any && !stack.is_empty() && !fits() {
            return None;
        }
        return hybrid_game::equip::mob_set_item_slot(level, id, e, stack);
    }
    written(
        entities
            .player_mut(id)
            .is_some_and(|p| player_slot_set(&mut p.inventory, slot, stack, armour_only)),
    )
}

/// A write without equip effects: nothing to emit when it took the stack.
fn written(ok: bool) -> Option<MobEquipped> {
    ok.then(MobEquipped::default)
}

/// The stack in a slot of a player's inventory ([`player_slot`]).
pub fn player_slot_get(inventory: &PlayerInventory, slot: EntitySlot) -> ItemStack {
    player_slot_ref(inventory, slot)
        .cloned()
        .unwrap_or_default()
}

/// The stack of [`player_slot_get`] without copying it; `None` for a slot players lack.
pub fn player_slot_ref(inventory: &PlayerInventory, slot: EntitySlot) -> Option<&ItemStack> {
    match slot {
        EntitySlot::Inventory(i) => Some(inventory.get(i)),
        EntitySlot::EnderChest(i) => inventory.ender_chest.get(i),
        EntitySlot::Cursor => Some(inventory.carried()),
        EntitySlot::Craft(i) => inventory.craft.get(i),
        EntitySlot::ItemEntity
        | EntitySlot::Equipment(_)
        | EntitySlot::Frame
        | EntitySlot::MobInventory(_)
        | EntitySlot::MountChest(_) => None,
    }
}

/// `SlotAccess.set` of a player's inventory slot; `armour_only`: armour slots below the head
/// take only their own armour ([`slot_put`]).
pub fn player_slot_set(
    inventory: &mut PlayerInventory,
    slot: EntitySlot,
    stack: ItemStack,
    armour_only: bool,
) -> bool {
    let target = match slot {
        EntitySlot::Inventory(i @ 36..=38) => {
            let wanted = match i {
                36 => EquipmentSlot::Feet,
                37 => EquipmentSlot::Legs,
                _ => EquipmentSlot::Chest,
            };
            if armour_only && !stack.is_empty() && item::equipment_slot(&stack) != wanted {
                return false;
            }
            inventory.get_mut(i)
        }
        EntitySlot::Inventory(i) => inventory.get_mut(i),
        EntitySlot::EnderChest(i) => inventory.ender_chest.get_mut(i),
        EntitySlot::Cursor => Some(inventory.carried_mut()),
        EntitySlot::Craft(i) => inventory.craft.get_mut(i),
        EntitySlot::ItemEntity
        | EntitySlot::Equipment(_)
        | EntitySlot::Frame
        | EntitySlot::MobInventory(_)
        | EntitySlot::MountChest(_) => None,
    };
    target.is_some_and(|t| {
        *t = stack;
        true
    })
}

/// The slot range of a slot source argument: its name and indices (a slot source from the
/// registry or inline goes through [`slots_arg`]).
pub fn slot_range(args: &Args, name: &str) -> Result<(String, Vec<i32>), CommandError> {
    match args.game(name) {
        Some(GameValue::SlotSource(SlotSourceArg::Range(range, slots))) => {
            Ok((range.clone(), slots.clone()))
        }
        Some(GameValue::SlotSource(SlotSourceArg::Source(_))) => Err(unsupported("slot source")),
        _ => Err(missing(name)),
    }
}

/// A slot source argument: a literal slot range, or a slot source of the registry (with its
/// id) or inline.
#[derive(Debug)]
pub enum SlotsArg {
    Range,
    Source(Option<String>, slot_source::Src),
}

pub fn slots_arg(args: &Args, name: &str, env: &Env<'_>) -> Result<SlotsArg, CommandError> {
    match args.game(name) {
        Some(GameValue::SlotSource(SlotSourceArg::Range(..))) => Ok(SlotsArg::Range),
        Some(GameValue::SlotSource(SlotSourceArg::Source(value))) => {
            let (id, json) = match value {
                hybrid_command::game_values::InlineOrId::Id(id) => {
                    (Some(id.clone()), serde_json::Value::String(id.clone()))
                }
                hybrid_command::game_values::InlineOrId::Inline(tag) => {
                    (None, crate::nbt_json::nbt_to_json(tag))
                }
            };
            let data = env.global.world.game();
            let src = slot_source::parse(&json, &data.loot)
                .map_err(|e| CommandError::new("command.exception", vec![ErrArg::Str(e)]))?;
            Ok(SlotsArg::Source(id, src))
        }
        _ => Err(missing(name)),
    }
}

/// `ERROR_*_INAPPLICABLE_SLOT` of a slot source: with its name, else the unnamed one.
fn no_such_slot(target: bool, name: Option<&str>) -> CommandError {
    match (target, name) {
        (true, Some(n)) => error(
            "commands.item.target.no_such_slot",
            vec![ErrArg::Str(n.to_owned())],
        ),
        (true, None) => error("commands.item.target.no_such_slot.unnamed", vec![]),
        (false, Some(n)) => error(
            "commands.item.source.no_such_slot",
            vec![ErrArg::Str(n.to_owned())],
        ),
        (false, None) => error("commands.item.source.no_such_slot.unnamed", vec![]),
    }
}

/// The slot providers of an item accessor `name`: its block container or its entities.
fn accessor_holders(
    args: &Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
    target: bool,
) -> Result<Vec<(slot_source::Holder, Option<Target>)>, CommandError> {
    use slot_source::Holder;
    if is_block(args, name) {
        let (_, c) = block_container(args, name, source, env, target)?;
        return Ok(vec![(Holder::Block(c), None)]);
    }
    Ok(item_entities(args, name, source, env)?
        .into_iter()
        .filter_map(|t| Some((Holder::Entity(t.entity?), Some(t))))
        .collect())
}

/// `getSlots(...).itemCopies()` of a slot source over providers.
fn source_copies(
    holders: &[slot_source::Holder],
    src: &slot_source::Src,
    source: &CommandSource,
    env: &Env<'_>,
) -> Vec<ItemStack> {
    let this = loot_cmd::own_local(source, env);
    holders
        .iter()
        .flat_map(|&h| {
            let ctx = slot_source::Ctx::new(h, this);
            slot_source::copies(env, &ctx, src)
        })
        .collect()
}

impl slot_source::Supply for Provider {
    fn has_next(&self) -> bool {
        Provider::has_next(self)
    }

    fn next(&mut self) -> ItemStack {
        Provider::next(self)
    }

    fn peek(&self) -> ItemStack {
        Provider::peek(self)
    }

    fn find_next_non_empty(&mut self) -> bool {
        if self.op == ItemOp::Fill {
            if !self.items.iter().any(|s| !s.is_empty()) {
                return false;
            }
            while self
                .items
                .get(self.index.checked_rem(self.items.len()).unwrap_or(0))
                .is_some_and(ItemStack::is_empty)
            {
                self.index = self.index.saturating_add(1);
            }
            return true;
        }
        while self.items.get(self.index).is_some_and(ItemStack::is_empty) {
            self.index = self.index.saturating_add(1);
        }
        self.index < self.items.len()
    }
}

/// `/item` with a target slot source from the registry or inline (`ItemCommands.setItems`,
/// `modifyItems` over `SlotCollection`s): one selector counts the selected slots of all
/// targets.
pub fn item_with_source(
    op: ItemOp,
    name: Option<&str>,
    src: &slot_source::Src,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    use slot_source::{Ctx, Holder, Selector};
    let block_target = is_block(args, "target");
    let this = loot_cmd::own_local(source, env);
    if op == ItemOp::Modify {
        let modifier = loot_cmd::resource_or_inline(args, "modifier")?;
        let holders = accessor_holders(args, "target", source, env, true)?;
        let sel = Selector::tracking(true);
        let mut tracker = Tracker::<Component>::default();
        let mut block_changed = 0;
        for (h, target) in holders {
            let mut ctx = Ctx::new(h, this);
            let count = slot_source::modify_with(env, &mut ctx, src, &sel, &mut |env, s| {
                loot_cmd::apply_modifier(env, source, &modifier, s)
            });
            ctx.finish(env);
            let count = i32::try_from(count?).unwrap_or(i32::MAX);
            match target {
                Some(t) => tracker.track(&t.display(env.global), count),
                None => block_changed = count,
            }
        }
        if sel.selected() == 0 {
            return Err(no_such_slot(true, name));
        }
        if block_target {
            return block_feedback(op, None, block_changed, args, source, env);
        }
        return tracker.feedback(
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
        );
    }
    if block_target {
        block_container(args, "target", source, env, true)?;
    }
    let (items, known) = source_items(args, source, env)?;
    let mut provider = Provider {
        items,
        index: 0,
        op,
    };
    let holders = accessor_holders(args, "target", source, env, true)?;
    let sel = Selector::tracking(false);
    let mut tracker = Tracker::<Component>::default();
    let mut block_changed = 0;
    for (h, target) in holders {
        provider.index = 0;
        let mut ctx = Ctx::new(h, this);
        let count = slot_source::replace(env, &mut ctx, src, &mut provider, &sel);
        ctx.finish(env);
        let count = i32::try_from(count?).unwrap_or(i32::MAX);
        match (h, target) {
            (Holder::Entity(_), Some(t)) => tracker.track(&t.display(env.global), count),
            _ => block_changed = count,
        }
    }
    if sel.selected() == 0 {
        return Err(no_such_slot(true, name));
    }
    if block_target {
        return block_feedback(op, known, block_changed, args, source, env);
    }
    replace_feedback(&tracker, known, source, env)
}

/// The `item` argument of `/item replace|fill|override`: its name for the success messages and
/// `ItemStack.toString()` ("<count> <id>") for the failure, which Vanilla formats as a string.
#[derive(Clone, Debug)]
pub struct Known {
    pub display: Component,
    pub text: String,
}

/// The stacks `/item replace|fill|override` puts: the `item` argument or the copies of the
/// source slots (through the modifier, if any).
pub fn source_items(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<(Vec<ItemStack>, Option<Known>), CommandError> {
    if args.has("item") {
        let input = ItemInput::of(args, "item", env)?;
        let stack = input.create(args.int("count").copied().unwrap_or(1))?;
        let known = Known {
            display: input.display(&stack),
            text: format!("{} {}", stack.count, ItemId(stack.item).name()),
        };
        return Ok((vec![stack], Some(known)));
    }
    let items = match slots_arg(args, "sourceSlots", env)? {
        SlotsArg::Range => {
            let (source_name, source_slots) = slot_range(args, "sourceSlots")?;
            let items = source_stacks(args, "source", &source_slots, source, env)?;
            if items.is_empty() {
                return Err(error(
                    "commands.item.source.no_such_slot",
                    vec![ErrArg::Str(source_name)],
                ));
            }
            items
        }
        SlotsArg::Source(name, src) => {
            let holders: Vec<_> = accessor_holders(args, "source", source, env, false)?
                .into_iter()
                .map(|(h, _)| h)
                .collect();
            let items = source_copies(&holders, &src, source, env);
            if items.is_empty() {
                return Err(no_such_slot(false, name.as_deref()));
            }
            items
        }
    };
    let items = if args.has("modifier") {
        let modifier = loot_cmd::resource_or_inline(args, "modifier")?;
        items
            .iter()
            .map(|i| loot_cmd::apply_modifier(env, source, &modifier, i))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        items
    };
    Ok((items, None))
}

/// The feedback of `/item` on a block (`BlockItemAccessor`'s messages; no change fails).
fn block_feedback(
    op: ItemOp,
    known: Option<Known>,
    changed: i32,
    args: &Args,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<i32, CommandError> {
    let (pos, _) = block_container(args, "target", source, env, true)?;
    if changed == 0 {
        return Err(match known {
            Some(item) => error(
                "commands.item.target.failed.known_item",
                vec![ErrArg::Str(item.text)],
            ),
            None => error("commands.item.target.failed", vec![]),
        });
    }
    let xyz = || [Arg::Int(pos.x), Arg::Int(pos.y), Arg::Int(pos.z)];
    let message = match (op, known) {
        (ItemOp::Modify, _) => Component::translatable_args(
            "commands.item.block.modify.success",
            std::iter::once(Arg::Int(changed)).chain(xyz()).collect(),
        ),
        (_, Some(item)) => Component::translatable_args(
            "commands.item.block.replace.success.known_item",
            std::iter::once(Arg::Int(changed))
                .chain(xyz())
                .chain(std::iter::once(Arg::from(item.display)))
                .collect(),
        ),
        (_, None) => Component::translatable_args(
            "commands.item.block.replace.success",
            std::iter::once(Arg::Int(changed)).chain(xyz()).collect(),
        ),
    };
    source.send_success(env.global, message, true);
    Ok(changed)
}

/// The stacks of the selected slots of an item accessor (`getSlots(...).itemCopies()`):
/// entities `source` or the container at block `source`, slots `slots`.
pub fn selected_stacks(
    block: bool,
    args: &Args,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<Vec<ItemStack>, CommandError> {
    if let SlotsArg::Source(_, src) = slots_arg(args, "slots", env)? {
        use slot_source::Holder;
        let holders: Vec<Holder> = if block {
            let c = args
                .coordinates("source")
                .ok_or_else(|| missing("source"))?;
            let p = exec::resolve_position(source, c);
            let pos = hybrid_base::BlockPos::containing(p.x, p.y, p.z);
            if !env.level.is_loaded(pos) {
                return Err(error("argument.pos.unloaded", vec![]));
            }
            if ContainerRef::at(env.level, pos).is_none() {
                return Err(error(
                    "commands.item.source.not_a_container",
                    vec![ErrArg::Int(pos.x), ErrArg::Int(pos.y), ErrArg::Int(pos.z)],
                ));
            }
            vec![Holder::Block(ContainerRef::Block(pos))]
        } else {
            let selector = args.selector("source").ok_or_else(|| missing("source"))?;
            select::optional(env, source, selector)?
                .iter()
                .filter_map(|t| t.entity.map(Holder::Entity))
                .collect()
        };
        return Ok(source_copies(&holders, &src, source, env));
    }
    let (_, slots) = slot_range(args, "slots")?;
    if block {
        let c = args
            .coordinates("source")
            .ok_or_else(|| missing("source"))?;
        let p = exec::resolve_position(source, c);
        let pos = hybrid_base::BlockPos::containing(p.x, p.y, p.z);
        if !env.level.is_loaded(pos) {
            return Err(error("argument.pos.unloaded", vec![]));
        }
        let Some(container) = hybrid_game::block::ContainerRef::at(env.level, pos) else {
            return Err(error(
                "commands.item.source.not_a_container",
                vec![ErrArg::Int(pos.x), ErrArg::Int(pos.y), ErrArg::Int(pos.z)],
            ));
        };
        let container = match container {
            hybrid_game::block::ContainerRef::Double(..) => {
                hybrid_game::block::ContainerRef::Block(pos)
            }
            other => other,
        };
        let size = container.size(env.level);
        return Ok(slots
            .iter()
            .filter_map(|&i| usize::try_from(i).ok().filter(|&i| i < size))
            .map(|i| container.get(env.level, i))
            .collect());
    }
    let selector = args.selector("source").ok_or_else(|| missing("source"))?;
    let targets = select::optional(env, source, selector)?;
    let entities = &env.level.entities;
    Ok(targets
        .iter()
        .filter_map(|t| t.entity)
        .flat_map(|id| {
            slots
                .iter()
                .filter_map(move |&i| entity_slot(entities, id, i))
                .map(move |slot| slot_get(entities, id, slot))
        })
        .collect())
}

/// `BlockItemAccessor.getContainer`: the container block entity at the loaded block of the
/// accessor `name` (a double chest's half alone).
pub fn block_container(
    args: &Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
    target: bool,
) -> Result<(hybrid_base::BlockPos, ContainerRef), CommandError> {
    let pos = execute::loaded_block_pos(args, name, source, env)?;
    if let Some(ContainerRef::Block(_) | ContainerRef::Double(..)) =
        ContainerRef::at(env.level, pos)
    {
        Ok((pos, ContainerRef::Block(pos)))
    } else {
        let key = if target {
            "commands.item.target.not_a_container"
        } else {
            "commands.item.source.not_a_container"
        };
        Err(error(
            key,
            vec![ErrArg::Int(pos.x), ErrArg::Int(pos.y), ErrArg::Int(pos.z)],
        ))
    }
}

/// Whether the item accessor `name` is a block.
pub fn is_block(args: &Args, name: &str) -> bool {
    matches!(args.get(name), Some(ArgValue::Coordinates(_)))
}

/// The entities of an item accessor.
pub fn item_entities(
    args: &Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<Vec<Target>, CommandError> {
    targets(args, name, source, env)
}

/// `/item replace|modify block <pos>`: the container's selected slots get the provided stacks
/// (or the modifier's result for every non-empty one); `setItem` always succeeds.
pub fn item_block(
    op: ItemOp,
    provider: Option<Provider>,
    known: Option<Known>,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let (pos, container) = block_container(args, "target", source, env, true)?;
    let (slots_name, slots) = slot_range(args, "slots")?;
    let size = container.size(env.level);
    let here: Vec<usize> = slots
        .iter()
        .filter_map(|&i| usize::try_from(i).ok().filter(|&i| i < size))
        .collect();
    let mut selected = 0usize;
    let mut changed = 0i32;
    if op == ItemOp::Modify {
        let modifier = loot_cmd::resource_or_inline(args, "modifier")?;
        for i in here {
            let stack = container.get(env.level, i);
            if stack.is_empty() {
                continue;
            }
            selected += 1;
            let mut result = loot_cmd::apply_modifier(env, source, &modifier, &stack)?;
            limit_to_container(&mut result);
            container.set(env.level, i, result);
            changed += 1;
        }
    } else if let Some(mut provider) = provider {
        for i in here {
            if !provider.has_next() {
                break;
            }
            selected += 1;
            let mut stack = provider.next();
            limit_to_container(&mut stack);
            container.set(env.level, i, stack);
            changed += 1;
        }
    }
    if changed > 0 {
        container.set_changed(env.level);
    }
    if selected == 0 {
        return Err(error(
            "commands.item.target.no_such_slot",
            vec![ErrArg::Str(slots_name)],
        ));
    }
    let xyz = || [Arg::Int(pos.x), Arg::Int(pos.y), Arg::Int(pos.z)];
    let message = match (op, known) {
        (ItemOp::Modify, _) => Component::translatable_args(
            "commands.item.block.modify.success",
            std::iter::once(Arg::Int(changed)).chain(xyz()).collect(),
        ),
        (_, Some(item)) => Component::translatable_args(
            "commands.item.block.replace.success.known_item",
            std::iter::once(Arg::Int(changed))
                .chain(xyz())
                .chain(std::iter::once(Arg::from(item.display)))
                .collect(),
        ),
        (_, None) => Component::translatable_args(
            "commands.item.block.replace.success",
            std::iter::once(Arg::Int(changed)).chain(xyz()).collect(),
        ),
    };
    source.send_success(env.global, message, true);
    Ok(changed)
}

/// `BaseContainerBlockEntity.setItem`: `limitSize(getMaxStackSize(stack))` (every container
/// block entity keeps the item's own maximum).
fn limit_to_container(stack: &mut ItemStack) {
    let max = item::max_stack_size(stack);
    if stack.count > max {
        stack.count = max;
    }
}

/// The copies of the stacks in the source slots of an item accessor `name` (`getItems`).
fn source_stacks(
    args: &Args,
    name: &str,
    slots: &[i32],
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<Vec<ItemStack>, CommandError> {
    if is_block(args, name) {
        let (_, container) = block_container(args, name, source, env, false)?;
        let size = container.size(env.level);
        return Ok(slots
            .iter()
            .filter_map(|&i| usize::try_from(i).ok().filter(|&i| i < size))
            .map(|i| container.get(env.level, i))
            .collect());
    }
    let sources = item_entities(args, name, source, env)?;
    let entities = &env.level.entities;
    Ok(sources
        .iter()
        .filter_map(|s| s.entity)
        .flat_map(|id| {
            slots
                .iter()
                .filter_map(move |&i| entity_slot(entities, id, i))
                .map(move |slot| slot_get(entities, id, slot))
        })
        .collect())
}

/// `ItemProvider` of the distributions: `of`, `cycle`, `of(...).orElseProvide(EMPTY)`.
#[derive(Debug)]
pub struct Provider {
    pub items: Vec<ItemStack>,
    pub index: usize,
    pub op: ItemOp,
}

impl Provider {
    pub fn has_next(&self) -> bool {
        match self.op {
            ItemOp::Fill => !self.items.is_empty(),
            ItemOp::Override => true,
            _ => self.index < self.items.len(),
        }
    }

    pub(crate) fn next(&mut self) -> ItemStack {
        let i = match self.op {
            ItemOp::Fill => self.index.checked_rem(self.items.len()).unwrap_or(0),
            _ => self.index,
        };
        self.index = self.index.saturating_add(1);
        self.items.get(i).cloned().unwrap_or_default()
    }

    /// `peek`: the stack [`Self::next`] gives next.
    pub(crate) fn peek(&self) -> ItemStack {
        let i = match self.op {
            ItemOp::Fill => self.index.checked_rem(self.items.len()).unwrap_or(0),
            _ => self.index,
        };
        self.items.get(i).cloned().unwrap_or_default()
    }
}
