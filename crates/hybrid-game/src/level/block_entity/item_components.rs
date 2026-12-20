//! Item components of block entities: collected into and applied from item stacks.

use super::super::Level;
use super::{BlockEntity, update_tag};
use crate::item::ItemStack;
use hybrid_base::BlockPos;
use hybrid_block::StateExt;
use hybrid_data::block::property::{COPPER_GOLEM_POSE, HONEY_LEVEL, LEVEL, TEST_BLOCK_MODE};
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::components::ids as components;
use hybrid_protocol::text::Component;

/// `BlockEntity.collectComponents`: the value of component `id` the block entity puts on the
/// item it drops (loot `copy_components`), as a wire value: its own (implicit) value, else the
/// one it keeps (`kept`, [`BlockEntities::kept_components`]).
pub fn collect_component_with(
    entity: &BlockEntity,
    kept: Option<&Compound>,
    id: u16,
) -> Option<Box<[u8]>> {
    if let Some(v) = collect_component(entity, id) {
        return Some(v);
    }
    let kept = kept?;
    let name = hybrid_item::item_nbt::component_type_name(id)?;
    hybrid_item::item_nbt::component_from_nbt(id, kept.get(name)?)
}

/// The `"components"` of saved block entity data.
pub(super) fn saved_components(nbt: &Compound) -> Option<Compound> {
    match nbt.get("components") {
        Some(Tag::Compound(c)) if !c.is_empty() => Some(c.clone()),
        _ => None,
    }
}

/// The components a block entity uses itself (`applyImplicitComponents`); the others of the
/// placed stack it keeps.
const IMPLICIT_COMPONENTS: [u16; 11] = [
    components::BLOCK_ENTITY_DATA,
    components::BLOCK_STATE,
    components::CUSTOM_NAME,
    components::LOCK,
    components::CONTAINER,
    components::CONTAINER_LOOT,
    components::BANNER_PATTERNS,
    components::PROFILE,
    components::NOTE_BLOCK_SOUND,
    components::POT_DECORATIONS,
    components::BEES,
];

/// What signs use themselves besides [`IMPLICIT_COMPONENTS`].
const SIGN_COMPONENTS: [u16; 3] = [
    components::SIGN_TEXT_FRONT,
    components::SIGN_TEXT_BACK,
    components::WAXED,
];

/// `BlockEntity.applyComponents`: the stack's component patch without the implicit
/// components (of a sign also its texts and `waxed`), in its saved form.
fn kept_of(stack: &ItemStack, sign: bool) -> Option<Compound> {
    let patch = stack.patch()?;
    let mut kept = patch.clone();
    let own: &[u16] = if sign { &SIGN_COMPONENTS } else { &[] };
    for &id in IMPLICIT_COMPONENTS.iter().chain(own) {
        kept.unset(id);
        if let Ok(i) = kept.removed.binary_search(&id) {
            kept.removed.remove(i);
        }
    }
    let (nbt, _) = hybrid_item::item_nbt::patch_to_nbt(&kept);
    (!nbt.is_empty()).then_some(nbt)
}

/// [`collect_component_with`] without kept components.
pub fn collect_component(entity: &BlockEntity, id: u16) -> Option<Box<[u8]>> {
    if id == components::LOCK {
        let lock = crate::block::lock::slot(entity)?.as_ref()?;
        return crate::block::lock::component(lock);
    }
    match entity {
        BlockEntity::Skull(skull) => skull.component(id),
        BlockEntity::Banner(banner) => banner.component(id),
        BlockEntity::DecoratedPot(pot) => pot.component(id),
        BlockEntity::ChiseledBookshelf(shelf) => {
            (id == components::CONTAINER).then(|| container_value(&shelf.items))
        }
        BlockEntity::Campfire(campfire) => {
            (id == components::CONTAINER).then(|| container_value(&campfire.items))
        }
        BlockEntity::Shelf(shelf) => {
            (id == components::CONTAINER).then(|| container_value(&shelf.items))
        }
        BlockEntity::EnchantingTable(name) => {
            if id == components::CUSTOM_NAME {
                encode_name(name.as_deref())
            } else {
                None
            }
        }
        BlockEntity::Beehive(hive) => hive.component(id),
        // `components()` of a statue: what it kept from the placed item or the golem's name.
        BlockEntity::CopperGolemStatue(kept) => {
            let name = hybrid_item::item_nbt::component_type_name(id)?;
            hybrid_item::item_nbt::component_from_nbt(id, kept.as_deref()?.get(name)?)
        }
        BlockEntity::Sign(sign) => match id {
            components::SIGN_TEXT_FRONT => sign.front.component(id),
            components::SIGN_TEXT_BACK => sign.back.component(id),
            components::WAXED => sign.waxed.then(|| Box::from([].as_slice())),
            _ => None,
        },
        BlockEntity::CommandBlock(block) => {
            if id == components::CUSTOM_NAME {
                encode_name(block.base.custom_name.as_ref())
            } else {
                None
            }
        }
        BlockEntity::Crafter(crafter) => {
            if id == components::CONTAINER {
                Some(container_value(&crafter.items))
            } else if id == components::CUSTOM_NAME {
                encode_name(crafter.custom_name.as_ref())
            } else if id == components::CONTAINER_LOOT {
                let table = crafter.loot_table.as_deref()?;
                Some(crate::block::chest_loot::component(
                    table,
                    crafter.loot_seed,
                ))
            } else {
                None
            }
        }
        _ => crate::block::container::component(entity, id),
    }
}

/// `ItemContainerContents.fromItems`: always a value (empty contents are an empty list).
fn container_value(items: &[ItemStack]) -> Box<[u8]> {
    hybrid_protocol::item::encode_container_contents(items).unwrap_or_else(|| Box::new([0]))
}

/// `CompoundTag.merge`: compounds merge key by key, everything else is replaced.
fn merge_compound(target: &mut Compound, other: &Compound) {
    for (key, value) in other.iter() {
        match (target.get_mut(key), value) {
            (Some(Tag::Compound(old)), Tag::Compound(new)) => merge_compound(old, new),
            _ => target.insert(key, value.clone()),
        }
    }
}

/// Whether the stack's `block_entity_data` holds `key` (`TypedEntityData.contains`).
pub fn block_entity_data_contains(stack: &ItemStack, key: &str) -> bool {
    let Some(wire) = stack.component(components::BLOCK_ENTITY_DATA) else {
        return false;
    };
    let mut reader = hybrid_protocol::codec::Reader::new(wire);
    if reader.varint().is_err() {
        return false;
    }
    let mut rest = reader.rest();
    let mut budget = hybrid_nbt::Budget::file();
    matches!(
        hybrid_nbt::read::read_network(&mut rest, &mut budget),
        Ok(Some(Tag::Compound(data))) if data.get(key).is_some()
    )
}

/// `BlockItem.updateCustomBlockEntityTag`: the item's `block_entity_data` merged into the
/// placed block entity (`TypedEntityData.loadInto`), if the types match; the operator-only
/// kinds (command blocks, lecterns, signs, spawners and trial spawners) only for players
/// that may use game master blocks.
pub fn apply_block_entity_data(
    level: &mut Level,
    pos: BlockPos,
    stack: &ItemStack,
    game_master: bool,
) -> bool {
    use hybrid_data::block::{BlockKind, ids};
    let Some(wire) = stack.component(components::BLOCK_ENTITY_DATA) else {
        return false;
    };
    let mut reader = hybrid_protocol::codec::Reader::new(wire);
    let Ok(type_id) = reader.varint() else {
        return false;
    };
    let mut rest = reader.rest();
    let mut budget = hybrid_nbt::Budget::file();
    let Ok(Some(Tag::Compound(data))) = hybrid_nbt::read::read_network(&mut rest, &mut budget)
    else {
        return false;
    };
    let state = level.block(pos);
    let kind = state.block().info().block_entity;
    if kind == u16::MAX || i32::from(kind) != type_id {
        return false;
    }
    let op_only = matches!(state.block().info().kind, BlockKind::CommandBlock)
        || state.is(ids::LECTERN)
        || state.is(ids::SPAWNER)
        || state.is(ids::TRIAL_SPAWNER)
        || crate::block::sign::is_sign(state.block());
    if op_only && !game_master {
        return false;
    }
    let Some(mut tag) = level.block_entity_nbt(pos) else {
        return false;
    };
    for key in ["id", "x", "y", "z"] {
        tag.remove(key);
    }
    let old = tag.clone();
    merge_compound(&mut tag, &data);
    tag != old && level.load_block_entity_nbt(pos, &tag)
}

/// `BlockItem.updateBlockEntityComponents`: `applyComponentsFromItemStack`, then `setChanged`
/// (comparators next to the placed block read it again).
pub fn apply_components(level: &mut Level, pos: BlockPos, stack: &ItemStack) {
    if level.block_entity(pos).is_none() {
        return;
    }
    apply_item_components(level, pos, stack);
    crate::block::container::set_changed(level, pos);
}

/// `BlockEntity.applyComponentsFromItemStack` of a placed block item.
fn apply_item_components(level: &mut Level, pos: BlockPos, stack: &ItemStack) {
    if !matches!(
        level.block_entity(pos),
        None | Some(BlockEntity::CopperGolemStatue(_))
    ) {
        let sign = matches!(level.block_entity(pos), Some(BlockEntity::Sign(_)));
        level
            .block_entities
            .set_kept_components(pos, kept_of(stack, sign));
    }
    let contents = || {
        stack
            .component(components::CONTAINER)
            .and_then(|v| hybrid_protocol::item::decode_container_contents(v).ok())
    };
    if let Some(lock) = level
        .block_entity_mut(pos)
        .and_then(crate::block::lock::slot_mut)
    {
        *lock = crate::block::lock::from_stack(stack);
    }
    match level.block_entity_mut(pos) {
        Some(BlockEntity::Skull(skull)) => skull.apply(stack),
        Some(BlockEntity::Banner(banner)) => banner.apply(stack),
        Some(BlockEntity::DecoratedPot(pot)) => pot.apply(stack),
        Some(BlockEntity::ChiseledBookshelf(shelf)) => {
            if let Some(items) = contents() {
                copy_into(&items, &mut shelf.items);
            }
        }
        Some(BlockEntity::Campfire(campfire)) => {
            if let Some(items) = contents() {
                copy_into(&items, &mut campfire.items);
            }
        }
        Some(BlockEntity::Shelf(shelf)) => {
            if let Some(items) = contents() {
                copy_into(&items, &mut shelf.items);
            }
        }
        Some(BlockEntity::EnchantingTable(name)) => {
            *name = decode_name(stack).map(Box::new);
        }
        // `BlockEntity.applyComponents` of a statue (no implicit components of its own): it
        // keeps the patch without `block_entity_data` and `block_state`.
        Some(BlockEntity::CopperGolemStatue(kept)) => {
            *kept = stack.patch().and_then(|patch| {
                // `split().added()`.
                let mut patch = patch.clone();
                patch.removed.clear();
                for id in [components::BLOCK_ENTITY_DATA, components::BLOCK_STATE] {
                    patch.unset(id);
                }
                let (nbt, _) = hybrid_item::item_nbt::patch_to_nbt(&patch);
                (!nbt.is_empty()).then(|| Box::new(nbt))
            });
        }
        // `SignBlockEntity.applyImplicitComponents`: both texts (`SignText.EMPTY` without
        // them) and `waxed`.
        Some(BlockEntity::Sign(sign)) => {
            use crate::block::sign::SignText;
            sign.front = SignText::of_component(stack, components::SIGN_TEXT_FRONT);
            sign.back = SignText::of_component(stack, components::SIGN_TEXT_BACK);
            sign.waxed = stack.component(components::WAXED).is_some();
        }
        // `CommandBlockEntity.applyImplicitComponents`: the custom name.
        Some(BlockEntity::CommandBlock(block)) => {
            block.base.custom_name = decode_name(stack);
        }
        Some(BlockEntity::Beehive(hive)) => {
            hive.apply(stack);
            level.block_entities.touch(pos.chunk());
            crate::block::beehive::placed_changed(level, pos);
            return;
        }
        Some(BlockEntity::Crafter(crafter)) => {
            if let Some(name) = decode_name(stack) {
                crafter.custom_name = Some(name);
            }
            if let Some(items) = contents() {
                copy_into(&items, &mut crafter.items);
            }
            if let Some((table, seed)) = stack
                .component(components::CONTAINER_LOOT)
                .and_then(crate::block::chest_loot::read_component)
            {
                crafter.loot_table = Some(table);
                crafter.loot_seed = seed;
            }
        }
        _ => {
            crate::block::container::apply_item_components(level, pos, stack);
            return;
        }
    }
    level.block_entities.touch(pos.chunk());
    let state = level.block(pos);
    if level
        .block_entity(pos)
        .is_some_and(|e| update_tag(e, state).is_some())
    {
        level.output().block_entity_updates.push(pos);
    }
}

/// `ItemContainerContents.copyInto`: slots in order, the rest emptied.
fn copy_into(items: &[ItemStack], target: &mut [ItemStack]) {
    for (i, slot) in target.iter_mut().enumerate() {
        *slot = items.get(i).cloned().unwrap_or_default();
    }
}

/// The `custom_name` component of a stack.
pub fn decode_name(stack: &ItemStack) -> Option<Component> {
    let bytes = stack.component(components::CUSTOM_NAME)?;
    let mut r = hybrid_protocol::codec::Reader::new(bytes);
    <Component as hybrid_protocol::codec::DecodeLimited>::decode_limited(&mut r, 2_097_152).ok()
}

/// A `custom_name` component value.
pub fn encode_name(name: Option<&Component>) -> Option<Box<[u8]>> {
    use hybrid_protocol::codec::Encode;
    let mut out = Vec::new();
    name?.encode(&mut out);
    Some(out.into_boxed_slice())
}

/// Prefix of stored component values that have no persistent form (yet): their wire bytes.
const WIRE_PREFIX: &str = "hybrid:";
/// [`WIRE_PREFIX`] in block entities saved before the project was renamed (#480), still read.
const LEGACY_WIRE_PREFIX: &str = "vanillite:";

/// Stores a component value under `key` in its persistent form (or its wire bytes).
pub fn save_component(out: &mut Compound, key: &str, type_id: u16, wire: &[u8]) {
    if let Some(tag) = hybrid_item::item_nbt::component_to_nbt(type_id, wire) {
        out.insert(key, tag);
    } else {
        let bytes: Vec<i8> = wire.iter().map(|b| i8::from_ne_bytes([*b])).collect();
        out.insert(format!("{WIRE_PREFIX}{key}"), Tag::ByteArray(bytes));
    }
}

/// Reads what [`save_component`] stored; invalid values read as none.
pub fn load_component(nbt: &Compound, key: &str, type_id: u16) -> Option<Box<[u8]>> {
    if let Some(tag) = nbt.get(key) {
        return hybrid_item::item_nbt::component_from_nbt(type_id, tag);
    }
    let Some(Tag::ByteArray(bytes)) = nbt
        .get(&format!("{WIRE_PREFIX}{key}"))
        .or_else(|| nbt.get(&format!("{LEGACY_WIRE_PREFIX}{key}")))
    else {
        return None;
    };
    let wire: Vec<u8> = bytes.iter().map(|b| b.to_ne_bytes()[0]).collect();
    hybrid_protocol::components::validate(
        type_id,
        &wire,
        &hybrid_protocol::item::InstalledRegistries,
    )
    .ok()?;
    Some(wire.into_boxed_slice())
}

/// The indices of `keys`, put one after the other into a new fastutil
/// `Object2ObjectOpenHashMap<BlockPos, _>` (a key already present keeps its slot), in the order
/// the map iterates them: open addressing on `HashCommon.mix(Vec3i.hashCode)`, growing at three
/// quarters full, iterated from the last slot down.
pub(crate) fn fastutil_map_order(keys: &[BlockPos]) -> Vec<usize> {
    let mix = |pos: BlockPos| {
        let h = pos
            .y
            .wrapping_add(pos.z.wrapping_mul(31))
            .wrapping_mul(31)
            .wrapping_add(pos.x)
            .wrapping_mul((0x9E37_79B9_u32).cast_signed());
        (h ^ (h.cast_unsigned() >> 16).cast_signed()).cast_unsigned() as usize
    };
    // `HashCommon.arraySize(expected, 0.75)` and `maxFill(n, 0.75)`.
    let array_size = |expected: usize| (expected * 4).div_ceil(3).next_power_of_two().max(2);
    let max_fill = |n: usize| (n * 3).div_ceil(4).min(n - 1);
    let mut slots: Vec<Option<usize>> = vec![None; array_size(16)];
    let mut size = 0;
    for (i, &key) in keys.iter().enumerate() {
        let mask = slots.len() - 1;
        let mut pos = mix(key) & mask;
        let mut present = false;
        while let Some(j) = slots[pos] {
            if keys[j] == key {
                present = true;
                break;
            }
            pos = (pos + 1) & mask;
        }
        if present {
            continue;
        }
        slots[pos] = Some(i);
        let before = size;
        size += 1;
        if before >= max_fill(slots.len()) {
            // `rehash`: the old slots from the last down.
            let n = array_size(size + 1);
            let mut grown = vec![None; n];
            for j in slots.iter().rev().flatten() {
                let mut pos = mix(keys[*j]) & (n - 1);
                while grown[pos].is_some() {
                    pos = (pos + 1) & (n - 1);
                }
                grown[pos] = Some(*j);
            }
            slots = grown;
        }
    }
    slots.into_iter().rev().flatten().collect()
}

/// The indices of `keys` in the order Vanilla creates pending block entities: put one after
/// the other into the `ProtoChunk`'s `java.util.HashMap<BlockPos, _>` (a key already present
/// keeps its place; 16 buckets, doubled beyond three quarters full), copied by `putAll` into
/// the `LevelChunk`'s new map (`tableSizeFor(ceil(n / 0.75))` buckets) and iterated by bucket
/// (`Vec3i.hashCode` spread by `HashMap.hash`), insertion order within a bucket. Buckets of
/// eight or more, which Java turns into trees, do not occur for the block entities of a chunk.
pub(crate) fn pending_map_order(keys: &[BlockPos]) -> Vec<usize> {
    let hash = |pos: BlockPos| {
        let h = pos
            .y
            .wrapping_add(pos.z.wrapping_mul(31))
            .wrapping_mul(31)
            .wrapping_add(pos.x)
            .cast_unsigned();
        (h ^ (h >> 16)) as usize
    };
    let mut seen = hybrid_base::hash::FxHashSet::default();
    let mut order: Vec<usize> = (0..keys.len()).filter(|&i| seen.insert(keys[i])).collect();
    let n = order.len();
    let mut proto = 16;
    while n * 4 > proto * 3 {
        proto *= 2;
    }
    let level = (n * 4).div_ceil(3).next_power_of_two();
    // Stable sorts: the proto map's order breaks the ties of the level chunk's buckets.
    for buckets in [proto, level] {
        order.sort_by_key(|&i| hash(keys[i]) & (buckets - 1));
    }
    order
}

// --- Pick block ------------------------------------------------------------------------------

/// A `block_state` component value with one property.
fn block_state_property(key: &str, value: &str) -> Box<[u8]> {
    let mut out = Vec::new();
    hybrid_protocol::codec::write_varint(&mut out, 1);
    hybrid_protocol::codec::write_str(&mut out, key);
    hybrid_protocol::codec::write_str(&mut out, value);
    out.into_boxed_slice()
}

/// The saved keys of the components a block entity collects (`removeComponentsFromTag`).
const COMPONENT_KEYS: [(u16, &[&str]); 10] = [
    (components::CUSTOM_NAME, &["CustomName"]),
    (components::LOCK, &["lock"]),
    (components::CONTAINER, &["Items", "item"]),
    (components::CONTAINER_LOOT, &["LootTable", "LootTableSeed"]),
    (components::BANNER_PATTERNS, &["patterns"]),
    (components::PROFILE, &["profile"]),
    (components::NOTE_BLOCK_SOUND, &["note_block_sound"]),
    (components::POT_DECORATIONS, &["sherds"]),
    (components::BEES, &["bees"]),
    (components::BLOCK_STATE, &[]),
];

/// `BlockState.getCloneItemStack(level, pos, includeData)` and, with `include_data`,
/// `ServerGamePacketListenerImpl.addBlockDataToItem`: the item a middle click picks, with the
/// components of banners, decorated pots, copper golem statues, light blocks and beehives;
/// with data, also the block entity's saved data and every component it collects.
pub fn pick_stack(level: &Level, pos: BlockPos, item: u16, include_data: bool) -> ItemStack {
    let state = level.block(pos);
    let entity = level.block_entities.get(pos);
    let kept = level.block_entities.kept_components(pos);
    let mut stack = ItemStack::new(item, 1);
    let collect_all = |stack: &mut ItemStack| {
        if let Some(entity) = entity {
            for (id, _) in COMPONENT_KEYS {
                if let Some(v) = collect_component(entity, id) {
                    stack.set_component(id, v);
                }
            }
        }
        if let Some(kept) = kept {
            let patch = hybrid_item::item_nbt::patch_from_nbt(kept);
            for (id, v) in patch.added {
                stack.set_component(id, v);
            }
            for id in patch.removed {
                stack.remove_component(id);
            }
        }
    };
    let block = state.block();
    let name = block.name();
    match entity {
        // `BannerBlockEntity.getItem` and `CopperGolemStatueBlockEntity.getItem`.
        Some(BlockEntity::Banner(_)) => collect_all(&mut stack),
        Some(BlockEntity::CopperGolemStatue(_)) => {
            collect_all(&mut stack);
            if let Some(pose) = state.get(COPPER_GOLEM_POSE) {
                stack.set_component(
                    components::BLOCK_STATE,
                    block_state_property("copper_golem_pose", pose.name()),
                );
            }
        }
        // `createDecoratedPotInstance(decorations)`.
        Some(BlockEntity::DecoratedPot(pot)) => {
            if let Some(v) = pot.component(components::POT_DECORATIONS) {
                stack.set_component(components::POT_DECORATIONS, v);
            }
        }
        _ => {}
    }
    if name == names::item::TEST_BLOCK {
        // `TestBlock.getCloneItemStack`: `setModeOnStack`.
        if let Some(mode) = state.get(TEST_BLOCK_MODE) {
            stack.set_component(
                components::BLOCK_STATE,
                block_state_property("mode", mode.name()),
            );
        }
    } else if name == names::block::LIGHT {
        if let Some(l) = state.get(LEVEL) {
            stack.set_component(
                components::BLOCK_STATE,
                block_state_property("level", &l.to_string()),
            );
        }
    } else if include_data
        && matches!(name, names::block::BEEHIVE | names::block::BEE_NEST)
        && let Some(h) = state.get(HONEY_LEVEL)
    {
        stack.set_component(
            components::BLOCK_STATE,
            block_state_property("honey_level", &h.to_string()),
        );
    }
    if include_data && let Some(entity) = entity {
        // `saveCustomOnly` without the collected components, then `collectComponents`.
        if let Some(mut nbt) = level.block_entity_nbt(pos) {
            for key in ["id", "x", "y", "z", "components"] {
                nbt.remove(key);
            }
            for (id, keys) in COMPONENT_KEYS {
                if collect_component(entity, id).is_some() {
                    for key in keys {
                        nbt.remove(key);
                    }
                }
            }
            let kind = block.info().block_entity;
            if nbt.is_empty() || kind == u16::MAX {
                stack.remove_component(components::BLOCK_ENTITY_DATA);
            } else {
                nbt.sort_java_hash_order();
                let mut wire = Vec::new();
                hybrid_protocol::codec::write_varint(&mut wire, i32::from(kind));
                if hybrid_nbt::write::write_network(&Tag::Compound(nbt), &mut wire).is_ok() {
                    stack.set_component(components::BLOCK_ENTITY_DATA, wire.into_boxed_slice());
                }
            }
        }
        collect_all(&mut stack);
    }
    stack
}
