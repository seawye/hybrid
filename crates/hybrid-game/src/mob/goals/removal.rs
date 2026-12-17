//! Plugin requests to remove a mob's Vanilla goals (`clear_goals`, `remove_vanilla_goals`)
//! and the keys Paper names Vanilla goals by.

use super::{Goal, NO_SLOT, Tick, Which, plugin, selector, selector_ref, stop_slot};

/// `GoalSelector.removeAllGoals` of the Vanilla goals a plugin cleared (`clear_goals`) or
/// removed by key (`remove_vanilla_goals`): the running ones stop, the locks of the others
/// move with them.
pub(super) fn clear_vanilla(t: &mut Tick<'_, '_>, which: Which) {
    let all = plugin::take_clear(t, which);
    let keys = plugin::take_removals(t, which);
    if !all && keys.is_empty() {
        return;
    }
    let gone: Vec<bool> = selector_ref(t, which)
        .slots
        .iter()
        .map(|s| all || keys.contains(&vanilla_key(&s.goal)))
        .collect();
    let n = gone.len();
    for (i, _) in gone.iter().enumerate().filter(|(_, g)| **g) {
        if !t.exists() {
            return;
        }
        stop_slot(t, which, i);
    }
    if !t.exists() {
        return;
    }
    let mut kept = 0;
    let new_index: Vec<Option<usize>> = gone
        .iter()
        .map(|g| {
            (!g).then(|| {
                kept += 1;
                kept - 1
            })
        })
        .collect();
    let s = selector(t, which);
    let mut i = 0;
    s.slots.retain(|_| {
        i += 1;
        !gone[i - 1]
    });
    for l in &mut s.locked {
        if *l != NO_SLOT {
            let i = usize::from(*l);
            let to = if i < n {
                new_index[i]
            } else {
                Some(i - (n - kept))
            };
            *l = to.and_then(|x| u8::try_from(x).ok()).unwrap_or(NO_SLOT);
        }
    }
}

/// Vanilla's goal classes whose names differ from the variants of [`Goal`].
const CLASS_NAMES: &[(&str, &str)] = &[
    ("Panic", "Panic"),
    ("Stroll", "WaterAvoidingRandomStroll"),
    ("LookAtPlayer", "LookAtPlayer"),
    ("RandomLook", "RandomLookAround"),
    ("Melee", "MeleeAttack"),
    ("Leap", "LeapAtTarget"),
    ("Bow", "RangedBowAttack"),
    ("NearestTarget", "NearestAttackableTarget"),
    ("HurtBy", "HurtByTarget"),
    ("EndermanFreeze", "EndermanFreezeWhenLookedAt"),
    ("EndermanStare", "EndermanLookForPlayer"),
    ("SitWhenOrdered", "SitWhenOrderedTo"),
    ("OwnerHurtBy", "OwnerHurtByTarget"),
    ("OwnerHurt", "OwnerHurtTarget"),
    ("NearestAttackable", "NearestAttackableTarget"),
    ("Avoid", "AvoidEntity"),
    ("Ranged", "RangedAttack"),
];

/// The variants that only wrap the goal of a family or a shared module.
const WRAPPERS: &[&str] = &[
    "Fam",
    "Common",
    "Guardian",
    "Wither",
    "Undead",
    "Illager",
    "Brainy",
    "Mount",
    "Companion",
    "Wildlife",
    "Village",
    "Move",
];

/// The key of a Vanilla goal as Paper names it (`GoalKey`): its class name in snake case
/// without `Goal`, e.g. `minecraft:melee_attack`.
pub fn vanilla_key(goal: &Goal) -> String {
    let text = format!("{goal:?}");
    let mut rest = text.as_str();
    let name = loop {
        let end = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(rest.len());
        let (name, tail) = rest.split_at(end);
        match tail.strip_prefix('(') {
            Some(inner) if WRAPPERS.contains(&name) => rest = inner,
            _ => break name,
        }
    };
    let name = CLASS_NAMES
        .iter()
        .find(|(v, _)| *v == name)
        .map_or(name, |(_, class)| class);
    let name = name.strip_suffix("Goal").unwrap_or(name);
    let mut key = String::from("minecraft:");
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                key.push('_');
            }
            key.push(c.to_ascii_lowercase());
        } else {
            key.push(c);
        }
    }
    key
}
