//! The selection rules of a trim: whether a stored chunk holds anything of players. Every rule
//! errs on the side of keeping: a chunk is trimmed only when its records show nothing a
//! player made, used or left there.

use hybrid_data::names;
use std::sync::Arc;

use hybrid_chunk::ProtoChunk;
use hybrid_nbt::{Budget, Compound, Tag};

use super::Keep;

/// Block entities that only players make, or that change the world when used (gateways
/// appear when the dragon dies).
const PLAYER_BLOCK_ENTITIES: [&str; 13] = [
    names::block_entity_type::SIGN,
    names::block_entity_type::HANGING_SIGN,
    names::block_entity_type::BANNER,
    names::block_entity_type::END_GATEWAY,
    names::block_entity_type::BEACON,
    names::block_entity_type::CONDUIT,
    names::block_entity_type::JUKEBOX,
    names::block_entity_type::COMMAND_BLOCK,
    names::block_entity_type::STRUCTURE_BLOCK,
    names::block_entity_type::JIGSAW,
    names::block_entity_type::SHULKER_BOX,
    names::block_entity_type::ENDER_CHEST,
    names::block_entity_type::CRAFTER,
];

/// Living entities that only players make.
const PLAYER_MOBS: [&str; 3] = [
    names::entity_type::ARMOR_STAND,
    names::entity_type::SNOW_GOLEM,
    names::entity_type::WITHER,
];

/// Tags of a chunk record that Vanilla writes besides the decoded ones; anything else (plugin
/// data like `ChunkBukkitValues`, tags of mods or of a newer version) keeps the chunk.
const VANILLA_EXTRA: [&str; 9] = [
    "structures",
    "blending_data",
    "below_zero_retrogen",
    "UpgradeData",
    "CarvingMask",
    "carving_mask",
    "Lights",
    "Entities",
    "entities",
];

/// Lists of players that vaults and trial spawners keep.
const PLAYER_LISTS: [&str; 3] = ["rewarded_players", "registered_players", "current_mobs"];

/// The rules a trim judges chunks by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Chunks players spent more ticks near (`InhabitedTime`) are kept.
    pub max_inhabited_ticks: i64,
}

/// A binary network-NBT compound; `None` if it is unreadable or no compound.
pub(crate) fn compound(bytes: &[u8]) -> Option<Compound> {
    match hybrid_nbt::read::read_network(&mut &bytes[..], &mut Budget::record(bytes.len())) {
        Ok(Some(Tag::Compound(c))) => Some(c),
        _ => None,
    }
}

/// Whether `chunk` (with the entities of its entities record) may be trimmed; else why it is
/// kept.
///
/// # Errors
/// The reason the chunk is kept.
pub fn judge(rules: &Rules, chunk: &ProtoChunk, entities: &[Arc<[u8]>]) -> Result<(), Keep> {
    if chunk.inhabited_time > rules.max_inhabited_ticks {
        return Err(Keep::Inhabited);
    }
    if let Some(extra) = &chunk.extra {
        let extra = compound(extra).ok_or(Keep::Unreadable)?;
        if extra.iter().any(|(key, _)| !VANILLA_EXTRA.contains(&key)) {
            return Err(Keep::UnknownData);
        }
        // Proto chunks keep the entities generation placed in the chunk record.
        for key in ["Entities", "entities"] {
            if let Some(Tag::List(list)) = extra.get(key)
                && list
                    .0
                    .iter()
                    .any(|e| e.as_compound().is_none_or(player_entity))
            {
                return Err(Keep::Entity);
            }
        }
    }
    for block_entity in &chunk.block_entities {
        let nbt = compound(&block_entity.nbt).ok_or(Keep::Unreadable)?;
        if player_block_entity(&nbt) {
            return Err(Keep::BlockEntity);
        }
    }
    for entity in chunk.entities.iter().chain(entities) {
        let nbt = compound(entity).ok_or(Keep::Unreadable)?;
        if player_entity(&nbt) {
            return Err(Keep::Entity);
        }
    }
    Ok(())
}

fn id(nbt: &Compound) -> &str {
    nbt.get("id").and_then(Tag::as_str).unwrap_or_default()
}

/// Whether a tag holds something: a non-empty list, compound, string or array, or any number.
fn filled(tag: Option<&Tag>) -> bool {
    match tag {
        None => false,
        Some(Tag::List(list)) => !list.0.is_empty(),
        Some(Tag::Compound(c)) => !c.is_empty(),
        Some(Tag::String(s)) => !s.is_empty(),
        Some(Tag::ByteArray(a)) => !a.is_empty(),
        Some(Tag::IntArray(a)) => !a.is_empty(),
        Some(Tag::LongArray(a)) => !a.is_empty(),
        Some(_) => true,
    }
}

/// Whether a list of players is filled anywhere in `nbt` (vaults, trial spawners).
fn has_player_list(nbt: &Compound, depth: u8) -> bool {
    nbt.iter().any(|(key, tag)| {
        (PLAYER_LISTS.contains(&key) && filled(Some(tag)))
            || (depth > 0
                && tag
                    .as_compound()
                    .is_some_and(|c| has_player_list(c, depth - 1)))
    })
}

/// Whether a block entity shows that players made or used it: a kind only players make, a
/// name, a lock, items that did not come from a loot table, a player head, a vault or trial
/// spawner that knows players.
pub fn player_block_entity(nbt: &Compound) -> bool {
    let id = id(nbt);
    if PLAYER_BLOCK_ENTITIES.contains(&id) {
        return true;
    }
    if filled(nbt.get("CustomName")) || filled(nbt.get("lock")) || filled(nbt.get("Lock")) {
        return true;
    }
    let looted = nbt.get("LootTable").is_some();
    if !looted && filled(nbt.get("Items")) {
        return true;
    }
    if ["item", "RecordItem", "Book"]
        .iter()
        .any(|key| filled(nbt.get(key)))
        && !looted
    {
        return true;
    }
    if id == names::block_entity_type::SKULL && filled(nbt.get("profile")) {
        return true;
    }
    has_player_list(nbt, 2)
}

/// Whether an entity shows that players made, owned or left it: anything that is not a mob
/// (items, frames, boats, minecarts without their loot, projectiles, displays, markers), a
/// mob only players make, a named, tamed, leashed, saddled or persistent mob, one from a
/// bucket, a villager that traded or knows players, a golem players built. Passengers are
/// judged the same way.
pub fn player_entity(nbt: &Compound) -> bool {
    let id = id(nbt);
    let living = nbt.get("Health").is_some();
    if !living {
        // Mineshafts' chest minecarts, while their loot was not taken.
        let natural_cart = id == names::entity_type::CHEST_MINECART
            && nbt.get("LootTable").is_some()
            && !filled(nbt.get("Items"))
            && !filled(nbt.get("CustomName"));
        return !natural_cart;
    }
    if PLAYER_MOBS.contains(&id) {
        return true;
    }
    if [
        "CustomName",
        "Owner",
        "leash",
        "Leash",
        "Trusted",
        "Gossips",
    ]
    .iter()
    .any(|key| filled(nbt.get(key)))
    {
        return true;
    }
    if [
        "Tame",
        "PersistenceRequired",
        "FromBucket",
        "PlayerCreated",
        "ChestedHorse",
    ]
    .iter()
    .any(|key| nbt.get_bool_or(key, false))
    {
        return true;
    }
    if nbt.get("Xp").and_then(Tag::as_i64).is_some_and(|xp| xp > 0)
        || filled(nbt.get("ConversionPlayer"))
        || filled(nbt.get("Inventory"))
        || filled(nbt.get("SaddleItem"))
    {
        return true;
    }
    if let Some(equipment) = nbt.get("equipment").and_then(Tag::as_compound)
        && (filled(equipment.get("saddle")) || filled(equipment.get("body")))
    {
        return true;
    }
    match nbt.get("Passengers") {
        Some(Tag::List(list)) => list
            .0
            .iter()
            .any(|p| p.as_compound().is_none_or(player_entity)),
        _ => false,
    }
}

/// POI types that mark places of players: lit nether portals and lodestones.
const PLAYER_POI: [&str; 2] = [names::block::NETHER_PORTAL, names::item::LODESTONE];

/// The blocks of a POI record (the root without `DataVersion`, as binary network NBT) that
/// mark places of players ([`PLAYER_POI`]).
pub fn player_places(poi: &[u8]) -> Vec<[i32; 3]> {
    let Some(root) = compound(poi) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let Some(sections) = root.get("Sections").and_then(Tag::as_compound) else {
        return out;
    };
    for (_, section) in sections.iter() {
        let Some(Tag::List(records)) = section.as_compound().and_then(|s| s.get("Records")) else {
            continue;
        };
        for record in records.0.iter().filter_map(Tag::as_compound) {
            let kind = record.get("type").and_then(Tag::as_str).unwrap_or_default();
            if let (true, Some(Tag::IntArray(pos))) =
                (PLAYER_POI.contains(&kind), record.get("pos"))
                && let [x, y, z] = pos[..]
            {
                out.push([x, y, z]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nbt(pairs: &[(&str, Tag)]) -> Compound {
        let mut c = Compound::new();
        for (k, v) in pairs {
            c.insert(*k, v.clone());
        }
        c
    }

    fn items() -> Tag {
        Tag::List(hybrid_nbt::List(vec![Tag::Compound(nbt(&[(
            "id",
            Tag::String("minecraft:diamond".into()),
        )]))]))
    }

    fn s(v: &str) -> Tag {
        Tag::String(v.into())
    }

    #[test]
    fn block_entities_of_players_keep_the_chunk() {
        let chest = |extra: &[(&str, Tag)]| {
            let mut c = nbt(&[("id", s("minecraft:chest"))]);
            for (k, v) in extra {
                c.insert(*k, v.clone());
            }
            c
        };
        // Natural: an unlooted chest, an empty one, a spawner, a bee nest.
        assert!(!player_block_entity(&chest(&[(
            "LootTable",
            s("minecraft:chests/simple_dungeon")
        )])));
        assert!(!player_block_entity(&chest(&[])));
        assert!(!player_block_entity(&nbt(&[(
            "id",
            s("minecraft:mob_spawner")
        )])));
        // Players: items without a loot table, a name, a lock, a sign, a gateway, a head.
        assert!(player_block_entity(&chest(&[("Items", items())])));
        assert!(player_block_entity(&chest(&[("CustomName", s("Loot"))])));
        assert!(player_block_entity(&chest(&[(
            "lock",
            Tag::Compound(nbt(&[("items", s("minecraft:stick"))]))
        )])));
        assert!(player_block_entity(&nbt(&[("id", s("minecraft:sign"))])));
        assert!(player_block_entity(&nbt(&[(
            "id",
            s("minecraft:end_gateway")
        )])));
        assert!(player_block_entity(&nbt(&[
            ("id", s("minecraft:skull")),
            ("profile", s("Notch"))
        ])));
        assert!(player_block_entity(&nbt(&[
            ("id", s("minecraft:lectern")),
            (
                "Book",
                Tag::Compound(nbt(&[("id", s("minecraft:written_book"))]))
            )
        ])));
        let rewarded = Tag::List(hybrid_nbt::List(vec![Tag::IntArray(vec![1, 2, 3, 4])]));
        assert!(player_block_entity(&nbt(&[
            ("id", s("minecraft:vault")),
            (
                "server_data",
                Tag::Compound(nbt(&[("rewarded_players", rewarded)]))
            )
        ])));
        assert!(!player_block_entity(&nbt(&[
            ("id", s("minecraft:vault")),
            ("server_data", Tag::Compound(Compound::new()))
        ])));
    }

    #[test]
    fn entities_of_players_keep_the_chunk() {
        let mob = |id: &str, extra: &[(&str, Tag)]| {
            let mut c = nbt(&[("id", s(id)), ("Health", Tag::Float(20.0))]);
            for (k, v) in extra {
                c.insert(*k, v.clone());
            }
            c
        };
        // Natural: a cow, a zombie with armour, a natural villager, a chicken jockey, an
        // unlooted mineshaft cart.
        assert!(!player_entity(&mob("minecraft:cow", &[])));
        assert!(!player_entity(&mob(
            "minecraft:zombie",
            &[(
                "equipment",
                Tag::Compound(nbt(&[(
                    "head",
                    Tag::Compound(nbt(&[("id", s("minecraft:iron_helmet"))]))
                )]))
            )]
        )));
        assert!(!player_entity(&mob(
            "minecraft:villager",
            &[("Xp", Tag::Int(0))]
        )));
        let jockey = Tag::List(hybrid_nbt::List(vec![Tag::Compound(mob(
            "minecraft:zombie",
            &[],
        ))]));
        assert!(!player_entity(&mob(
            "minecraft:chicken",
            &[("Passengers", jockey)]
        )));
        assert!(!player_entity(&nbt(&[
            ("id", s("minecraft:chest_minecart")),
            ("LootTable", s("minecraft:chests/abandoned_mineshaft"))
        ])));
        // Players: items, frames, boats, looted carts, named, tamed, leashed, persistent,
        // bucket, saddled, traded villagers, built golems, player-only mobs, passengers.
        for id in [
            "minecraft:item",
            "minecraft:item_frame",
            "minecraft:oak_boat",
            "minecraft:chest_minecart",
            "minecraft:block_display",
        ] {
            assert!(player_entity(&nbt(&[("id", s(id))])), "{id}");
        }
        assert!(player_entity(&mob("minecraft:armor_stand", &[])));
        assert!(player_entity(&mob("minecraft:snow_golem", &[])));
        assert!(player_entity(&mob(
            "minecraft:cow",
            &[("CustomName", s("Bessie"))]
        )));
        assert!(player_entity(&mob(
            "minecraft:wolf",
            &[("Owner", Tag::IntArray(vec![1, 2, 3, 4]))]
        )));
        assert!(player_entity(&mob(
            "minecraft:horse",
            &[("Tame", Tag::Byte(1))]
        )));
        assert!(player_entity(&mob(
            "minecraft:cow",
            &[("leash", Tag::IntArray(vec![1, 64, 1]))]
        )));
        assert!(player_entity(&mob(
            "minecraft:zombie",
            &[("PersistenceRequired", Tag::Byte(1))]
        )));
        assert!(player_entity(&mob(
            "minecraft:axolotl",
            &[("FromBucket", Tag::Byte(1))]
        )));
        assert!(player_entity(&mob(
            "minecraft:pig",
            &[(
                "equipment",
                Tag::Compound(nbt(&[(
                    "saddle",
                    Tag::Compound(nbt(&[("id", s("minecraft:saddle"))]))
                )]))
            )]
        )));
        assert!(player_entity(&mob(
            "minecraft:villager",
            &[("Xp", Tag::Int(10))]
        )));
        assert!(player_entity(&mob(
            "minecraft:iron_golem",
            &[("PlayerCreated", Tag::Byte(1))]
        )));
        let named = Tag::List(hybrid_nbt::List(vec![Tag::Compound(mob(
            "minecraft:zombie",
            &[("CustomName", s("Bob"))],
        ))]));
        assert!(player_entity(&mob(
            "minecraft:chicken",
            &[("Passengers", named)]
        )));
    }

    #[test]
    fn portals_and_lodestones_are_places_of_players() {
        let record = |kind: &str, pos: [i32; 3]| {
            Tag::Compound(nbt(&[
                ("type", s(kind)),
                ("pos", Tag::IntArray(pos.to_vec())),
                ("free_tickets", Tag::Int(0)),
            ]))
        };
        let section = nbt(&[
            ("Valid", Tag::Byte(1)),
            (
                "Records",
                Tag::List(hybrid_nbt::List(vec![
                    record("minecraft:nether_portal", [1, 70, 2]),
                    record("minecraft:home", [3, 70, 4]),
                    record("minecraft:lodestone", [5, 71, 6]),
                ])),
            ),
        ]);
        let root = nbt(&[(
            "Sections",
            Tag::Compound(nbt(&[("4", Tag::Compound(section))])),
        )]);
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_network_compound(&root, &mut bytes).unwrap();
        assert_eq!(player_places(&bytes), vec![[1, 70, 2], [5, 71, 6]]);
    }
}
