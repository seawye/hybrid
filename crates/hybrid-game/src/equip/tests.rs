//! Guard: a mob's equipment changes through `setItemSlot` ([`super::mob_set_slot`],
//! [`super::mob_set_item_slot`], [`super::tick_set_item_slot`]) so `onEquipItem` plays the
//! equip sound from the mob's random and posts `equip` / `unequip`.

use std::collections::BTreeMap;
use std::path::Path;

/// A new mob gets its equipment before its first tick, where `onEquipItem` does nothing.
const SPAWN: &str = "spawn equipment of a mob that has not ticked yet";
/// `hurtAndBreak` changes the worn stack itself.
const WEAR: &str = "damage changes the worn stack in place";

/// The files that write a mob's equipment slots directly, how often, and why Vanilla runs no
/// `onEquipItem` there. A count may only go down.
const DIRECT_WRITES: &[(&str, usize, &str)] = &[
    ("hybrid-game/src/block/spawner.rs", 1, SPAWN),
    (
        "hybrid-game/src/carried.rs",
        1,
        "a lodestone compass changes in place",
    ),
    (
        "hybrid-game/src/crossbow.rs",
        4,
        "the crossbow and its ammunition change in place",
    ),
    (
        "hybrid-game/src/decoration/stand.rs",
        1,
        "a broken stand empties its `EntityEquipment` without `setItemSlot`",
    ),
    ("hybrid-game/src/equip.rs", 3, "`setItemSlot` itself"),
    ("hybrid-game/src/lightning.rs", 1, SPAWN),
    (
        "hybrid-game/src/menu/mount.rs",
        1,
        "the stack a menu click changes in place; `setItem` runs `onEquipItem`",
    ),
    ("hybrid-game/src/mob/attack/wear.rs", 1, WEAR),
    (
        "hybrid-game/src/mob/combat/death.rs",
        1,
        "a used totem shrinks in place",
    ),
    (
        "hybrid-game/src/mob/combat/dying.rs",
        1,
        "the slots of a dying mob, whose caller runs `onEquipItem`",
    ),
    (
        "hybrid-game/src/mob/consume.rs",
        1,
        "an eaten stack shrinks in place",
    ),
    ("hybrid-game/src/mob/conversion.rs", 1, SPAWN),
    (
        "hybrid-game/src/mob/equipment.rs",
        9,
        "spawn equipment, reading, loading and the death drops, whose caller runs `onEquipItem`",
    ),
    ("hybrid-game/src/mob/fam/brainy/piglin.rs", 3, SPAWN),
    (
        "hybrid-game/src/mob/fam/companion/fox.rs",
        3,
        "spawn equipment, and the item in the mouth at the death, whose caller runs `onEquipItem`",
    ),
    ("hybrid-game/src/mob/fam/companion/horse.rs", 3, SPAWN),
    (
        "hybrid-game/src/mob/fam/companion/wolf.rs",
        2,
        "worn and repaired wolf armor changes in place",
    ),
    ("hybrid-game/src/mob/fam/illager/mod.rs", 1, SPAWN),
    ("hybrid-game/src/mob/fam/illager/pillager.rs", 2, SPAWN),
    ("hybrid-game/src/mob/fam/illager/raider.rs", 2, SPAWN),
    ("hybrid-game/src/mob/fam/illager/vex.rs", 1, SPAWN),
    ("hybrid-game/src/mob/fam/mount/allay.rs", 1, "a unit test"),
    (
        "hybrid-game/src/mob/fam/mount/transport.rs",
        1,
        "a stack merged into a container shrinks in place",
    ),
    ("hybrid-game/src/mob/fam/undead/skeletons.rs", 2, SPAWN),
    ("hybrid-game/src/mob/fam/undead/zombies.rs", 1, "only reads"),
    (
        "hybrid-game/src/mob/fam/undead/zombies/conversion.rs",
        1,
        "only reads",
    ),
    (
        "hybrid-game/src/mob/fam/undead/zombies/finalize.rs",
        5,
        SPAWN,
    ),
    (
        "hybrid-game/src/mob/fam/undead/zombies/frostbite.rs",
        1,
        SPAWN,
    ),
    ("hybrid-game/src/mob/fam/wildlife/strider.rs", 2, SPAWN),
    ("hybrid-game/src/mob/item_components.rs", 1, SPAWN),
    ("hybrid-game/src/mob/kinds/setup.rs", 2, SPAWN),
    ("hybrid-game/src/mob/living/wear.rs", 1, WEAR),
    ("hybrid-game/src/raid/mod.rs", 3, SPAWN),
];

/// The code forms of a direct write to `MobData::equipment`, without white space (a call may
/// be split over lines).
const PATTERNS: &[&str] = &[
    "equipment.set(",
    "equipment.items[",
    "equipment.items.get_mut",
    "equipment.items.iter_mut",
    "&mutm.equipment.items",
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
        let mut text = hybrid_platform::fs::read_to_string(&path).unwrap_or_default();
        text.retain(|c| !c.is_whitespace());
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
        .map(|&(f, n, _)| (f.to_owned(), n))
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
