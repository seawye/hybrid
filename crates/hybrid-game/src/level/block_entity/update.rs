//! Prepare block entity replacements before committing a plugin block update.

use super::{
    BlockEntity, BlockPos, BlockState, Compound, Level, Tag, foreign_key, foreign_of, load,
    new_block_entity, save, saved_components,
};
use crate::level::update;
use hybrid_item::item_nbt::{component_from_nbt, stack_from_nbt};
use hybrid_protocol::components_nbt::type_by_name;

impl Level {
    /// Apply top-level replacements and deletions to the target block as one change.
    /// No callbacks run between the chunk write and installing the prepared entity.
    pub fn update_block_state(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        flags: u32,
        fields: &Compound,
        remove: &[&str],
    ) -> bool {
        let Some(old) = self.loaded_block(pos) else {
            return false;
        };
        if !self.in_height(pos.y) {
            return false;
        }
        let replace = state.block() != old.block();
        let data = !fields.is_empty() || !remove.is_empty();
        let prepared = if data {
            let Some(prepared) = self.prepare_entity(pos, state, replace, fields, remove) else {
                return false;
            };
            Some(prepared)
        } else {
            None
        };
        let install = |level: &mut Self, old: BlockState| {
            let removed = if replace {
                let entity = level.block_entities.remove(pos);
                if old.block().info().block_entity != u16::MAX
                    && entity.is_none()
                    && let Some(entries) = level.chunks.block_entities_mut(pos.chunk())
                {
                    entries.retain(|d| d.pos != pos);
                }
                entity
            } else {
                None
            };
            if let Some((entity, nbt)) = prepared {
                level.install_entity(pos, entity, &nbt, removed.as_ref(), old);
                level.block_entities.touch(pos.chunk());
                crate::block::technical::structure_block::loaded(level, pos);
                level.send_block_entity_updated(pos);
            } else if replace {
                level.block_entity_placed(state, pos);
                level.finish_removal(pos, old, removed.as_ref());
            }
            true
        };
        if old == state {
            return install(self, old);
        }
        self.change_block(
            pos,
            state,
            flags | update::SKIP_BLOCK_ENTITY_SIDEEFFECTS,
            crate::level::UPDATE_LIMIT,
            install,
        )
    }

    fn prepare_entity(
        &self,
        pos: BlockPos,
        state: BlockState,
        replace: bool,
        fields: &Compound,
        remove: &[&str],
    ) -> Option<(BlockEntity, Compound)> {
        let mut nbt = if replace {
            save(&new_block_entity(state)?, state, pos)
        } else {
            self.block_entity(pos)?;
            self.block_entity_nbt(pos)?
        };
        let metadata = |key: &str| matches!(key, "id" | "x" | "y" | "z");
        for key in remove {
            if metadata(key) || fields.get(key).is_some() {
                return None;
            }
            nbt.remove(key);
        }
        for (key, value) in fields.iter() {
            if metadata(key) {
                return None;
            }
            nbt.insert(key, value.clone());
        }
        if let Some(Tag::List(entries)) = nbt.get_mut("Items") {
            entries.0.sort_by_key(|t| {
                t.as_compound()
                    .and_then(|c| c.get("Slot"))
                    .and_then(Tag::as_i64)
            });
        }
        // The disk loader is tolerant: invalid slots, components and unknown fields may
        // silently disappear. Reject a lossy conversion before changing either object.
        let entity = load(self.game_data(), state, &nbt)?;
        let mut saved = save(&entity, state, pos);
        self.listener_uuids(&entity, &mut saved);
        if !matches!(entity, BlockEntity::CopperGolemStatue(_))
            && let Some(c) = saved_components(&nbt)
        {
            saved.insert("components", c);
        }
        for (key, value) in nbt.iter() {
            if foreign_key(key) {
                continue;
            }
            if let Some(actual) = saved.get(key) {
                if !equivalent(value, actual) {
                    return None;
                }
            } else if !omitted_default(key, value) {
                return None;
            }
        }
        if remove.iter().any(|key| saved.get(key).is_some()) {
            return None;
        }
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_named("", &nbt, &mut bytes).ok()?;
        let mut budget = hybrid_nbt::Budget::input(bytes.len());
        hybrid_nbt::read::read_named(&mut bytes.as_slice(), &mut budget).ok()?;
        Some((entity, nbt))
    }

    pub(super) fn finish_removal(
        &mut self,
        pos: BlockPos,
        old: BlockState,
        removed: Option<&BlockEntity>,
    ) {
        match removed {
            Some(BlockEntity::Jukebox(_)) => crate::block::jukebox::removed(self, pos, old),
            Some(BlockEntity::Beacon(_)) => crate::block::beacon::removed(self, pos),
            _ => {}
        }
    }

    pub(super) fn install_entity(
        &mut self,
        pos: BlockPos,
        entity: BlockEntity,
        nbt: &Compound,
        removed: Option<&BlockEntity>,
        old: BlockState,
    ) {
        let previous_auto = match self.block_entities.get(pos) {
            Some(BlockEntity::CommandBlock(c)) => Some(c.auto),
            _ => None,
        };
        let statue = matches!(entity, BlockEntity::CopperGolemStatue(_));
        let sign = match &entity {
            BlockEntity::Sign(sign) if sign.allow_op_features => Some(sign.clone()),
            _ => None,
        };
        self.block_entities.insert(pos, entity);
        if !statue {
            self.block_entities
                .set_kept_components(pos, saved_components(nbt));
        }
        self.block_entities.set_kept_foreign(pos, foreign_of(nbt));
        self.finish_removal(pos, old, removed);
        if let Some(mut sign) = sign {
            crate::block::sign::resolve_lines(self, pos, &mut sign);
            if let Some(BlockEntity::Sign(current)) = self.block_entity_mut(pos) {
                *current = sign;
            }
        }
        crate::block::technical::command_block::loaded(self, pos, previous_auto);
    }
}

fn omitted_default(key: &str, value: &Tag) -> bool {
    match value {
        Tag::List(list) => key == "Items" && list.0.is_empty(),
        Tag::Compound(c) => {
            c.is_empty() && matches!(key, "lock" | "components" | "Book" | "RecordItem" | "item")
        }
        Tag::Long(0) => key == "LootTableSeed",
        _ => false,
    }
}

fn equivalent(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Compound(x), Tag::Compound(y)) => {
            let equal = x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|other| equivalent(v, other)));
            equal || same_item(x, y)
        }
        (Tag::List(x), Tag::List(y)) => {
            x.0.len() == y.0.len()
                && x.0
                    .iter()
                    .zip(&y.0)
                    .all(|(left, right)| equivalent(left, right))
        }
        _ => a == b,
    }
}

/// Whether an item reads back whole though its saved form spells it differently: a count of 1
/// or a component's default written out, components in another order.
fn same_item(given: &Compound, saved: &Compound) -> bool {
    let number =
        |c: &Compound, key: &str, default: Option<i64>| c.get(key).map_or(default, Tag::as_i64);
    let known = |key: &str| matches!(key, "id" | "count" | "components" | "Slot");
    let whole = match given.get("components") {
        None => true,
        Some(Tag::Compound(components)) => {
            components
                .iter()
                .all(|(key, value)| match key.strip_prefix('!') {
                    Some(name) => type_by_name(name).is_some(),
                    None => {
                        type_by_name(key).is_some_and(|t| component_from_nbt(t, value).is_some())
                    }
                })
        }
        Some(_) => false,
    };
    whole
        && given.iter().all(|(key, _)| known(key))
        && number(given, "count", Some(1)) == number(saved, "count", Some(1))
        && number(given, "Slot", None) == number(saved, "Slot", None)
        && !stack_from_nbt(saved).is_empty()
        && stack_from_nbt(given) == stack_from_nbt(saved)
}
