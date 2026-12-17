//! Adventure mode `can_place_on` and `can_break` checks with their block predicates.

use super::super::PlayContext;
use crate::item::ItemStack;
use crate::state::Level;
use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_nbt::Tag;
use hybrid_protocol::codec::Reader;
use hybrid_protocol::components::ids;

/// `ItemStack.canPlaceOnBlockInAdventureMode`.
pub(crate) fn can_place_on(ctx: &PlayContext<'_>, stack: &ItemStack, pos: BlockPos) -> bool {
    adventure_allows_state(
        ctx.data,
        ctx.level.level(),
        ctx.level.block(pos),
        pos,
        stack.component(ids::CAN_PLACE_ON),
    )
}

/// `ItemStack.canBreakBlockInAdventureMode`.
pub(crate) fn can_break(ctx: &PlayContext<'_>, stack: &ItemStack, pos: BlockPos) -> bool {
    adventure_allows_state(
        ctx.data,
        ctx.level.level(),
        ctx.level.block(pos),
        pos,
        stack.component(ids::CAN_BREAK),
    )
}

/// `AdventureModePredicate.test` of an encoded `can_place_on` / `can_break` component: any of
/// its block predicates matches the block at `pos`.
pub fn adventure_allows(
    data: &super::super::GameData,
    level: Option<&Level>,
    component: Option<&[u8]>,
    pos: BlockPos,
) -> bool {
    let Some(level) = level else {
        return false;
    };
    adventure_allows_state(data, Some(level), level.block(pos), pos, component)
}

fn adventure_allows_state(
    data: &super::super::GameData,
    level: Option<&Level>,
    state: BlockState,
    pos: BlockPos,
    component: Option<&[u8]>,
) -> bool {
    let Some(component) = component else {
        return false;
    };
    let mut r = Reader::new(component);
    let Ok(n) = r.varint() else {
        return false;
    };
    for _ in 0..n.clamp(0, 256) {
        match block_predicate(data, level, &mut r, state, pos) {
            Some(true) => return true,
            Some(false) => {}
            None => return false,
        }
    }
    false
}

/// `BlockPredicate.matches` of one encoded predicate (`None` if it cannot be read).
fn block_predicate(
    data: &super::super::GameData,
    level: Option<&Level>,
    r: &mut Reader<'_>,
    state: BlockState,
    pos: BlockPos,
) -> Option<bool> {
    let mut matches = true;
    if r.u8().ok()? != 0 {
        let n = r.varint().ok()?;
        if n == 0 {
            let tag = r.string(32767).ok()?;
            matches &= data.block_in_tag(state.block().0, tag);
        } else {
            let mut any = false;
            for _ in 0..n.saturating_sub(1).clamp(0, 4096) {
                any |= r.varint().ok()? == i32::from(state.block().0);
            }
            matches &= any;
        }
    }
    if r.u8().ok()? != 0 {
        let n = r.varint().ok()?;
        for _ in 0..n.clamp(0, 256) {
            let name = r.string(32767).ok()?.to_owned();
            let value = state.value_by_name(&name);
            if r.u8().ok()? != 0 {
                let exact = r.string(32767).ok()?;
                matches &= value == Some(exact);
            } else {
                let min = if r.u8().ok()? != 0 {
                    Some(r.string(32767).ok()?.to_owned())
                } else {
                    None
                };
                let max = if r.u8().ok()? != 0 {
                    Some(r.string(32767).ok()?.to_owned())
                } else {
                    None
                };
                matches &= value.is_some_and(|v| in_range(state, &name, v, min, max));
            }
        }
    }
    if r.u8().ok()? != 0 {
        let mut input = r.rest();
        let mut budget = hybrid_nbt::read::Budget::new(1 << 16, 64);
        let tag = hybrid_nbt::read::read_network(&mut input, &mut budget).ok()??;
        let consumed = r.rest().len().saturating_sub(input.len());
        r.skip(consumed).ok()?;
        let entity = level.and_then(|level| level.block_entity_nbt(pos));
        matches &= entity.is_some_and(|e| nbt_contains(&Tag::Compound(e), &tag));
    }
    // Component matchers: `matches(BlockInWorld)` tests only the state and the NBT, so
    // `AdventureModePredicate` ignores them.
    let exact = r.varint().ok()?;
    for _ in 0..exact.clamp(0, 256) {
        let type_id = u16::try_from(r.varint().ok()?).ok()?;
        let len = hybrid_protocol::components::value_len(type_id, r.rest()).ok()?;
        r.skip(len).ok()?;
    }
    let partial = r.varint().ok()?;
    for _ in 0..partial.clamp(0, 64) {
        // A predicate type or a component type, then the value as NBT.
        r.u8().ok()?;
        r.varint().ok()?;
        let mut input = r.rest();
        let mut budget = hybrid_nbt::read::Budget::new(1 << 16, 64);
        hybrid_nbt::read::read_network(&mut input, &mut budget).ok()?;
        let consumed = r.rest().len().saturating_sub(input.len());
        r.skip(consumed).ok()?;
    }
    Some(matches)
}

/// `StatePropertiesPredicate.RangedMatcher`: the value lies between the bounds (by the
/// property's value order, as `Property.getValue(name)` comparables).
fn in_range(
    state: BlockState,
    name: &str,
    value: &str,
    min: Option<String>,
    max: Option<String>,
) -> bool {
    let Some(info) = state
        .block()
        .info()
        .properties
        .iter()
        .filter_map(|&p| hybrid_data::block::PROPERTIES.get(usize::from(p)))
        .find(|p| p.name == name)
    else {
        return false;
    };
    let order = |v: &str| -> Option<i64> {
        match v.parse::<i64>() {
            Ok(n) => Some(n),
            Err(_) => info
                .values
                .iter()
                .position(|x| *x == v)
                .and_then(|i| i64::try_from(i).ok()),
        }
    };
    let Some(v) = order(value) else {
        return false;
    };
    if let Some(min) = min
        && order(&min).is_none_or(|m| v < m)
    {
        return false;
    }
    if let Some(max) = max
        && order(&max).is_none_or(|m| v > m)
    {
        return false;
    }
    true
}

/// `NbtUtils.compareNbt(expected, actual, true)`: `actual` holds everything in `expected`.
fn nbt_contains(actual: &Tag, expected: &Tag) -> bool {
    match (expected, actual) {
        (Tag::Compound(e), Tag::Compound(a)) => e
            .iter()
            .all(|(k, v)| a.get(k).is_some_and(|av| nbt_contains(av, v))),
        (Tag::List(e), Tag::List(a)) => {
            e.0.is_empty() && a.0.is_empty()
                || e.0
                    .iter()
                    .all(|ev| a.0.iter().any(|av| nbt_contains(av, ev)))
        }
        (e, a) => e == a,
    }
}

// --- use -------------------------------------------------------------------------------------
