//! Lookups in the large tables of Vanilla's fixer classes, which the build extracts from the
//! pinned server jar into `hybrid_data::datafix` (nothing of them is in the repository).

use hybrid_data::datafix::{
    BLOCK_STATE_BY_ID, BLOCK_STATES, DAMAGE_IDS, ENTITY_BLOCK_IDS, ID_BY_OLD, ID_BY_OLD_NAME,
    ITEM_FLATTENING, ITEM_FLATTENING_IDS, NONE, StateTag,
};

/// A block state as Vanilla's fixers of 1.13 write it: the name and the properties (sorted by
/// name; empty when the tag has no `Properties`, no state of the tables has empty ones).
pub(super) type LegacyState = (&'static str, &'static [(&'static str, &'static str)]);

fn legacy(tag: &'static StateTag) -> LegacyState {
    (tag.name, tag.properties)
}

/// The state object of `BlockStateData.MAP` (after `finalizeMaps`) for the numeric block
/// `id << 4 | metadata`: an index into the distinct state objects ([`state`]), `None` when the
/// slot is empty (ids 4096 and up, and the unknown block ids 253 and 254). Two indices are the
/// same object exactly when they are equal, which the flattening's identity palette needs.
pub(super) fn legacy_state_index(id: u16) -> Option<u16> {
    BLOCK_STATE_BY_ID
        .get(usize::from(id))
        .copied()
        .filter(|&i| i != NONE)
}

/// The state object with the index `index` of [`legacy_state_index`].
pub(super) fn state(index: u16) -> Option<LegacyState> {
    BLOCK_STATES.get(usize::from(index)).map(legacy)
}

/// `BlockStateData.getTag(id)`: the 1.13 state of the numeric block `id << 4 | metadata`
/// (0..4096), `None` for ids Vanilla has no state for (where `getTag` gives air).
pub(super) fn legacy_block_state(id: u16) -> Option<LegacyState> {
    legacy_state_index(id).and_then(state)
}

/// `BlockStateData.upgradeBlock(String)`: the 1.13 name of a block named before 1.13, `None`
/// when Vanilla keeps the name (no state of 1.12 has it).
pub(super) fn upgrade_block_name(name: &str) -> Option<&'static str> {
    let i = ID_BY_OLD_NAME
        .binary_search_by(|(old, _)| (*old).cmp(name))
        .ok()?;
    let (_, id) = ID_BY_OLD_NAME.get(i)?;
    legacy_block_state(*id).map(|(name, _)| name)
}

/// `BlockStateData.upgradeBlockStateTag`: the 1.13 state of a named state of 1.12
/// (`{Name, Properties}`, `properties` empty for a tag without `Properties`), `None` when Vanilla
/// keeps it unchanged. The caller makes sure the tag is exactly that: a string `Name`, a
/// compound of string `Properties` that is not empty, nothing else (Vanilla compares the whole
/// tag).
pub(super) fn upgrade_block_state(name: &str, properties: &[(&str, &str)]) -> Option<LegacyState> {
    let mut sorted = properties.to_vec();
    sorted.sort_unstable();
    let i = ID_BY_OLD
        .binary_search_by(|(old, _)| (old.name, old.properties).cmp(&(name, sorted.as_slice())))
        .ok()?;
    let (_, id) = ID_BY_OLD.get(i)?;
    legacy_block_state(*id)
}

/// `EntityBlockStateFix`'s map: the numeric id of a block name of 1.12 (`getBlockId` takes 0
/// for `None`).
pub(super) fn legacy_block_id(name: &str) -> Option<u16> {
    ENTITY_BLOCK_IDS
        .binary_search_by(|(old, _)| (*old).cmp(name))
        .ok()
        .and_then(|i| ENTITY_BLOCK_IDS.get(i))
        .map(|(_, id)| *id)
}

/// `ItemStackTheFlatteningFix.updateItem`: the 1.13 id of the 1.12 item `id` with `damage`,
/// `None` when the item keeps its id.
pub(super) fn flattened_item(id: &str, damage: i32) -> Option<&'static str> {
    ITEM_FLATTENING_IDS.binary_search(&id).ok()?;
    let lookup = |key: &str| {
        ITEM_FLATTENING
            .binary_search_by(|(k, _)| (*k).cmp(key))
            .ok()
            .and_then(|i| ITEM_FLATTENING.get(i))
            .map(|(_, new)| *new)
    };
    lookup(&format!("{id}.{damage}")).or_else(|| lookup(&format!("{id}.0")))
}

/// `ItemStackTheFlatteningFix.DAMAGE_IDS`: items whose damage value is a durability (kept in
/// `tag.Damage`) rather than a variant.
pub(super) fn is_damageable_item(id: &str) -> bool {
    DAMAGE_IDS.binary_search(&id).is_ok()
}
