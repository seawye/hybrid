//! Guard of `load_block_entity_nbt` on a live block entity: what Vanilla's `loadAdditional`
//! does not load keeps running.

use hybrid_base::BlockPos;
use hybrid_data::block::ids;

use super::block_entity::BlockEntity as E;
use super::tests::flat_level;
use super::update;

/// Loading data into a live block entity (`/data merge block`, Paper's `BlockState.update`)
/// keeps what Vanilla's `loadAdditional` does not load: the ringing bell, the active conduit,
/// the creaking heart's signal and the chest's viewers.
#[test]
fn loading_block_entity_data_keeps_runtime_state() {
    let mut level = flat_level();
    let [bell, conduit, heart, chest] = [0, 2, 4, 6].map(|x| BlockPos::new(x, -60, 8));
    for (pos, block) in [
        (bell, ids::BELL),
        (conduit, ids::CONDUIT),
        (heart, ids::CREAKING_HEART),
        (chest, ids::CHEST),
    ] {
        assert!(level.set_block(pos, block.default_state(), update::ALL));
    }
    match level.block_entity_mut(bell) {
        Some(E::Bell(b)) => {
            b.shaking = true;
            b.ticks = 7;
            b.resonating = true;
            b.resonation_ticks = 12;
        }
        other => panic!("bell: {other:?}"),
    }
    match level.block_entity_mut(conduit) {
        Some(E::Conduit(c)) => {
            c.active = true;
            c.hunting = true;
            c.frame = 42;
        }
        other => panic!("conduit: {other:?}"),
    }
    match level.block_entity_mut(heart) {
        Some(E::CreakingHeart(h)) => {
            h.output_signal = 9;
            h.emitter = 3;
            h.ticker = 17;
        }
        other => panic!("creaking heart: {other:?}"),
    }
    match level.block_entity_mut(chest) {
        Some(E::Container(c)) => c.openers = 2,
        other => panic!("chest: {other:?}"),
    }
    for pos in [bell, conduit, heart, chest] {
        let mut nbt = level.block_entity_nbt(pos).expect("saved");
        let mut bukkit = hybrid_nbt::Compound::new();
        bukkit.insert("plugin:key", hybrid_nbt::Tag::Int(1));
        nbt.insert("PublicBukkitValues", hybrid_nbt::Tag::Compound(bukkit));
        nbt.insert("Purpur.Custom", 42);
        nbt.insert("Paper.Custom", 7);
        assert!(level.load_block_entity_nbt(pos, &nbt));
        let saved = level.block_entity_nbt(pos).expect("saved");
        for key in ["PublicBukkitValues", "Purpur.Custom", "Paper.Custom"] {
            assert_eq!(saved.get(key), nbt.get(key), "{key}");
        }
    }
    assert!(matches!(level.block_entities.get(bell),
        Some(E::Bell(b)) if b.shaking && b.ticks == 7 && b.resonating && b.resonation_ticks == 12));
    assert!(matches!(level.block_entities.get(conduit),
        Some(E::Conduit(c)) if c.active && c.hunting && c.frame == 42));
    assert!(matches!(level.block_entities.get(heart),
        Some(E::CreakingHeart(h)) if h.output_signal == 9 && h.emitter == 3 && h.ticker == 17));
    assert!(matches!(level.block_entities.get(chest), Some(E::Container(c)) if c.openers == 2));
}
