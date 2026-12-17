//! Guard: a mob's equipment changes through `setItemSlot` ([`super::mob_set_slot`],
//! [`super::mob_set_item_slot`], [`super::tick_set_item_slot`]) so `onEquipItem` plays the
//! equip sound from the mob's random and posts `equip` / `unequip`.

use std::collections::BTreeMap;
use std::path::Path;

/// The files that still write a mob's equipment slots directly, with how often: spawn
/// equipment (before the first tick, where `onEquipItem` does nothing), loading, conversions,
/// death and the mob behaviours not moved to `setItemSlot` yet. A count may only go down.
const DIRECT_WRITES: &[(&str, usize)] = &[
    ("hybrid-game/src/block/spawner.rs", 1),
    ("hybrid-game/src/block/trial_spawner.rs", 2),
    ("hybrid-game/src/carried.rs", 1),
    ("hybrid-game/src/crossbow.rs", 4),
    ("hybrid-game/src/decoration/stand.rs", 2),
    ("hybrid-game/src/equip.rs", 3),
    ("hybrid-game/src/lightning.rs", 1),
    ("hybrid-game/src/menu/mount.rs", 1),
    ("hybrid-game/src/mob/attack/wear.rs", 1),
    ("hybrid-game/src/mob/combat/death.rs", 1),
    ("hybrid-game/src/mob/conversion.rs", 1),
    ("hybrid-game/src/mob/equipment.rs", 8),
    ("hybrid-game/src/mob/fam/brainy/piglin.rs", 4),
    ("hybrid-game/src/mob/fam/companion/fox.rs", 2),
    ("hybrid-game/src/mob/fam/companion/horse.rs", 3),
    ("hybrid-game/src/mob/fam/companion/panda.rs", 3),
    ("hybrid-game/src/mob/fam/companion/wolf.rs", 3),
    ("hybrid-game/src/mob/fam/illager/mod.rs", 1),
    ("hybrid-game/src/mob/fam/illager/pillager.rs", 2),
    ("hybrid-game/src/mob/fam/illager/raider.rs", 4),
    ("hybrid-game/src/mob/fam/illager/vex.rs", 1),
    ("hybrid-game/src/mob/fam/illager/witch.rs", 1),
    ("hybrid-game/src/mob/fam/mount/copper_golem.rs", 4),
    ("hybrid-game/src/mob/fam/mount/transport.rs", 2),
    ("hybrid-game/src/mob/fam/undead/cubes/interact.rs", 5),
    ("hybrid-game/src/mob/fam/undead/cubes/paper.rs", 1),
    ("hybrid-game/src/mob/fam/undead/skeletons.rs", 1),
    ("hybrid-game/src/mob/fam/undead/zombies.rs", 1),
    ("hybrid-game/src/mob/fam/undead/zombies/conversion.rs", 1),
    ("hybrid-game/src/mob/fam/undead/zombies/finalize.rs", 2),
    ("hybrid-game/src/mob/fam/undead/zombies/frostbite.rs", 1),
    ("hybrid-game/src/mob/fam/village/ai/running.rs", 2),
    ("hybrid-game/src/mob/fam/village/trader.rs", 1),
    ("hybrid-game/src/mob/fam/wildlife/dolphin.rs", 1),
    ("hybrid-game/src/mob/fam/wildlife/golem.rs", 1),
    ("hybrid-game/src/mob/fam/wildlife/strider.rs", 1),
    ("hybrid-game/src/mob/item_components.rs", 1),
    ("hybrid-game/src/mob/kinds/setup.rs", 2),
    ("hybrid-game/src/mob/living/wear.rs", 1),
    ("hybrid-game/src/mob/tame.rs", 1),
    ("hybrid-game/src/raid/mod.rs", 2),
];

/// The code forms of a direct write to `MobData::equipment`.
const PATTERNS: &[&str] = &[
    "equipment.set(",
    "equipment.items[",
    "equipment.items.get_mut",
    "equipment.items.iter_mut",
    "&mut m.equipment.items",
];

fn scan(dir: &Path, crates: &Path, found: &mut BTreeMap<String, usize>) {
    let Ok(entries) = hybrid_platform::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "tests" {
                scan(&path, crates, found);
            }
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") || name == "tests.rs" {
            continue;
        }
        let text = hybrid_platform::fs::read_to_string(&path).unwrap_or_default();
        let n: usize = PATTERNS.iter().map(|p| text.matches(p).count()).sum();
        if n > 0 {
            let rel = path.strip_prefix(crates).unwrap_or(&path);
            found.insert(rel.to_string_lossy().replace('\\', "/"), n);
        }
    }
}

#[test]
fn mob_equipment_is_set_through_set_item_slot() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = BTreeMap::new();
    for entry in hybrid_platform::fs::read_dir(&crates)
        .into_iter()
        .flatten()
        .flatten()
    {
        scan(&entry.path().join("src"), &crates, &mut found);
    }
    let baseline: BTreeMap<String, usize> = DIRECT_WRITES
        .iter()
        .map(|&(f, n)| (f.to_owned(), n))
        .collect();
    let mut wrong = Vec::new();
    for (file, &n) in &found {
        let allowed = baseline.get(file).copied().unwrap_or(0);
        if n > allowed {
            wrong.push(format!(
                "{file}: {n} direct writes to a mob's equipment, {allowed} allowed: set it with \
                 crate::equip::mob_set_slot, mob_set_item_slot or tick_set_item_slot \
                 (setItemSlot with onEquipItem)"
            ));
        } else if n < allowed {
            wrong.push(format!(
                "{file}: {n} direct writes, lower its DIRECT_WRITES entry from {allowed}"
            ));
        }
    }
    for (file, &allowed) in &baseline {
        if !found.contains_key(file) {
            wrong.push(format!(
                "{file}: no direct writes left, remove its DIRECT_WRITES entry ({allowed})"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
