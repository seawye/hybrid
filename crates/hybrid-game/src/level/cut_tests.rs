//! The incremental journal cut ([`super::cut`]): what it writes, what it leaves to the record
//! round, and the shadow check against a full cut (which runs in every test build).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "small random test values"
)]

use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_world::entity::EntityId;

use super::Level;
use super::tests::flat_level;
use crate::level::tiles::inline_fork;

fn spawn(level: &mut Level, snbt: &str) -> EntityId {
    let before: Vec<EntityId> = level.entities.store.ids().collect();
    assert!(level.load_entity(hybrid_nbt::snbt::parse_compound(snbt).expect("snbt")));
    level
        .entities
        .store
        .ids()
        .find(|id| !before.contains(id))
        .expect("spawned")
}

fn marked(level: &Level) -> Vec<ChunkPos> {
    let mut chunks: Vec<ChunkPos> = level.entities.cut_chunks().into_iter().collect();
    chunks.sort_unstable_by_key(|c| (c.x, c.z));
    chunks
}

/// Moving inside a chunk is left to the record round; an item change, a chunk change and
/// riding go into the cut, which then agrees with a full one.
#[test]
fn cut_takes_item_membership_and_riding_changes_only() {
    let mut level = flat_level();
    let (a, b) = (ChunkPos::new(0, 0), ChunkPos::new(1, 0));
    let pig = spawn(
        &mut level,
        "{id:\"minecraft:pig\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,2,3,4]}",
    );
    let item = spawn(
        &mut level,
        "{id:\"minecraft:item\",Pos:[20.5d,-60.0d,4.5d],UUID:[I;5,6,7,8],\
         Item:{id:\"minecraft:diamond\",count:3}}",
    );
    level.save_cut(&inline_fork);
    assert_eq!(marked(&level).len(), 0);
    assert_eq!(level.chunks.stored_entities(a).len(), 1);
    assert_eq!(level.chunks.stored_entities(b).len(), 1);

    if let Some(mut e) = level.entities.store.get_mut(pig) {
        e.set_pos(Vec3::new(6.5, -60.0, 6.5));
    }
    assert_eq!(marked(&level).len(), 0, "a move inside the chunk is state");

    if let Some(data) = level.entities.item_mut(item) {
        data.stack.shrink(1);
    }
    assert_eq!(marked(&level), [b]);
    level.save_cut(&inline_fork);
    assert_eq!(marked(&level).len(), 0);

    if let Some(mut e) = level.entities.store.get_mut(pig) {
        e.set_pos(Vec3::new(18.5, -60.0, 6.5));
    }
    assert_eq!(marked(&level), [a, b]);
    level.save_cut(&inline_fork);
    assert_eq!(level.chunks.stored_entities(a).len(), 0);
    assert_eq!(level.chunks.stored_entities(b).len(), 2);

    let chicken = spawn(
        &mut level,
        "{id:\"minecraft:chicken\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;9,9,9,9]}",
    );
    level.save_cut(&inline_fork);
    level.entities.add_passenger(chicken, pig, false);
    assert!(marked(&level).contains(&a) && marked(&level).contains(&b));
    level.save_cut(&inline_fork);
    assert_eq!(
        level.chunks.stored_entities(a).len(),
        0,
        "the rider went with the pig"
    );
}

/// The record round writes what the cut left out; a despawned entity's marks go.
#[test]
fn record_round_writes_the_rest() {
    let mut level = flat_level();
    let pig = spawn(
        &mut level,
        "{id:\"minecraft:pig\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,2,3,4]}",
    );
    level.save_cut(&inline_fork);
    let stored = level.chunks.stored_entities(ChunkPos::new(0, 0)).to_vec();
    if let Some(mut e) = level.entities.store.get_mut(pig) {
        e.set_pos(Vec3::new(6.5, -60.0, 6.5));
    }
    level.save_cut(&inline_fork);
    assert_eq!(
        level.chunks.stored_entities(ChunkPos::new(0, 0)),
        &stored[..]
    );
    level.start_record_round();
    level.step_record_round(std::time::Duration::from_secs(1), &inline_fork);
    assert_ne!(
        level.chunks.stored_entities(ChunkPos::new(0, 0)),
        &stored[..]
    );

    level.entities.cut_mark(pig);
    level.entities.despawn_kept(pig);
    level.save_cut(&inline_fork);
    assert_eq!(level.entities.cut.entities.len(), 0);
    assert_eq!(marked(&level).len(), 0);
}

/// A chunk's records worked out in parts on several threads are the inline ones in their
/// order; a step leaves a chunk that would not fit its budget to the next one.
#[test]
fn record_round_splits_chunks_among_threads_and_steps() {
    let mut level = flat_level();
    for i in 0..40 {
        spawn(
            &mut level,
            &format!(
                "{{id:\"minecraft:pig\",Pos:[{}.5d,-60.0d,{}.5d],UUID:[I;{i},7,7,7]}}",
                i % 16,
                i / 16
            ),
        );
    }
    spawn(
        &mut level,
        "{id:\"minecraft:pig\",Pos:[1.5d,-60.0d,1.5d],UUID:[I;99,7,7,7],Saddle:1b,\
         Passengers:[{id:\"minecraft:chicken\",Pos:[1.5d,-59.0d,1.5d],UUID:[I;98,7,7,7]}]}",
    );
    spawn(
        &mut level,
        "{id:\"minecraft:cow\",Pos:[20.5d,-60.0d,4.5d],UUID:[I;97,7,7,7]}",
    );
    let threads = |n: usize, job: &(dyn Fn(usize) + Sync)| {
        std::thread::scope(|s| {
            for i in 0..n {
                s.spawn(move || job(i));
            }
        });
    };
    let chunk = ChunkPos::new(0, 0);
    let inline = level.entity_list(chunk).expect("loaded");
    assert_eq!(inline.0.len(), 41);
    assert_eq!(level.entity_list_with(chunk, &threads), Some(inline));

    level.start_record_round();
    assert_eq!(level.record_cut.round.len(), 2);
    level.record_cut.per_record = std::time::Duration::from_secs(1);
    level.step_record_round(std::time::Duration::from_secs(1), &threads);
    assert_eq!(level.record_cut.round.len(), 1, "the second chunk waits");
    level.step_record_round(std::time::Duration::from_secs(1), &threads);
    assert_eq!(level.record_cut.round, []);
}

/// Block entities: only chunks with a change since their list was written.
#[test]
fn cut_takes_changed_block_entities() {
    let mut level = flat_level();
    let pos = BlockPos::new(3, -60, 3);
    let chest = hybrid_data::block::ids::CHEST.default_state();
    assert!(level.set_block(pos, chest, crate::update::ALL));
    level.save_cut(&inline_fork);
    assert_eq!(level.block_entities.cut_chunks().len(), 0);
    assert!(level.block_entities.get_mut(pos).is_some());
    assert_eq!(level.block_entities.cut_chunks(), [ChunkPos::new(0, 0)]);
    level.save_cut(&inline_fork);
    assert_eq!(level.block_entities.cut_chunks().len(), 0);
}

/// The shadow check finds a record whose items differ from the live entity.
#[test]
fn shadow_check_finds_a_stale_record() {
    let mut level = flat_level();
    let item = spawn(
        &mut level,
        "{id:\"minecraft:item\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;5,6,7,8],\
         Item:{id:\"minecraft:diamond\",count:3}}",
    );
    level.save_cut(&inline_fork);
    assert!(level.cut_divergence().is_none());
    if let Some(data) = level.entities.item_mut(item) {
        data.stack.shrink(2);
    }
    level.entities.cut_written(ChunkPos::new(0, 0), &[item]);
    let found = level.cut_divergence().expect("divergence");
    assert!(found.contains("diamond"), "{found}");
}

/// Random item changes, moves over the chunk line, riding, chest changes, despawns and record
/// rounds: every cut agrees with a full one in items, entities and riding (the shadow check
/// inside [`Level::save_cut`] fails the test otherwise).
#[test]
fn random_changes_keep_every_cut_equal_to_a_full_one() {
    use crate::level::block_entity::BlockEntity;
    let mut level = flat_level();
    let chests = [BlockPos::new(3, -60, 3), BlockPos::new(19, -60, 3)];
    let chest = hybrid_data::block::ids::CHEST.default_state();
    for pos in chests {
        assert!(level.set_block(pos, chest, crate::update::ALL));
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut ids: Vec<EntityId> = Vec::new();
    for step in 0..600u32 {
        let pick = |ids: &[EntityId], r: u64| ids.get(r as usize % ids.len().max(1)).copied();
        match next(9) {
            0 => {
                let (x, z, count) = (next(32), next(16), 1 + next(64));
                let kind = ["item", "pig", "chicken"][next(3) as usize];
                let extra = if kind == "item" {
                    format!(",Item:{{id:\"minecraft:diamond\",count:{count}}}")
                } else {
                    String::new()
                };
                ids.push(spawn(
                    &mut level,
                    &format!(
                        "{{id:\"minecraft:{kind}\",Pos:[{x}.5d,-60.0d,{z}.5d],\
                         UUID:[I;7,7,{step},1]{extra}}}"
                    ),
                ));
            }
            1 => {
                if let Some(id) = pick(&ids, next(1000))
                    && let Some(data) = level.entities.item_mut(id)
                {
                    data.stack.grow(1);
                }
            }
            2 => {
                let (x, z) = (next(32), next(16));
                if let Some(id) = pick(&ids, next(1000))
                    && let Some(mut e) = level.entities.store.get_mut(id)
                {
                    e.set_pos(Vec3::new(x as f64 + 0.5, -60.0, z as f64 + 0.5));
                }
            }
            3 => {
                if let (Some(a), Some(b)) = (pick(&ids, next(1000)), pick(&ids, next(1000)))
                    && a != b
                    && level.entities.store.contains(a)
                    && level.entities.store.contains(b)
                    && level.entities.vehicle_of(a).is_none()
                    && level.entities.passengers_of(a).is_empty()
                    && crate::mob::root_vehicle(&level.entities, b) != a
                {
                    level.entities.add_passenger(a, b, false);
                }
            }
            4 => {
                if let Some(id) = pick(&ids, next(1000)) {
                    level.entities.remove_passenger(id);
                }
            }
            5 => {
                let pos = chests[next(2) as usize];
                let slot = next(27) as usize;
                if let Some(BlockEntity::Container(c)) = level.block_entities.get_mut(pos) {
                    c.items[slot] = crate::item::ItemStack::new(
                        hybrid_data::item::ids::DIAMOND.0,
                        1 + next(64) as i32,
                    );
                }
            }
            6 => {
                if let Some(id) = pick(&ids, next(1000))
                    && level.entities.passengers_of(id).is_empty()
                {
                    level.entities.remove_passenger(id);
                    level.entities.despawn_kept(id);
                    ids.retain(|&i| i != id);
                }
            }
            7 => {
                level.start_record_round();
                level.step_record_round(std::time::Duration::from_micros(next(200)), &inline_fork);
            }
            _ => {
                level.save_cut(&inline_fork);
                // What recovery would find in this group: exactly the live diamonds.
                assert_eq!(
                    stored_diamonds(&level),
                    live_diamonds(&level, &chests),
                    "step {step}"
                );
            }
        }
    }
    level.save_cut(&inline_fork);
    assert!(level.cut_divergence().is_none());
    assert!(live_diamonds(&level, &chests) > 1000);
    assert_eq!(stored_diamonds(&level), live_diamonds(&level, &chests));
}

/// The diamonds the live items and chests hold, read from the live state.
fn live_diamonds(level: &Level, chests: &[BlockPos]) -> i64 {
    use crate::level::block_entity::BlockEntity;
    let diamond = hybrid_data::item::ids::DIAMOND.0;
    let count = |s: &crate::item::ItemStack| {
        if s.item == diamond {
            i64::from(s.count)
        } else {
            0
        }
    };
    let items: i64 = level
        .entities
        .all_items()
        .map(|(_, d)| count(&d.stack))
        .sum();
    let in_chests: i64 = chests
        .iter()
        .filter_map(|&p| match level.block_entities.get(p) {
            Some(BlockEntity::Container(c)) => Some(c.items.iter().map(count).sum::<i64>()),
            _ => None,
        })
        .sum();
    items + in_chests
}

/// The diamonds in the stored entity and block entity lists of the level's chunks.
fn stored_diamonds(level: &Level) -> i64 {
    fn sum(tag: &hybrid_nbt::Tag) -> i64 {
        use hybrid_nbt::Tag;
        match tag {
            Tag::Compound(c) => {
                if let (Some(Tag::String(id)), Some(Tag::Int(n))) = (c.get("id"), c.get("count"))
                    && id == "minecraft:diamond"
                {
                    return i64::from(*n);
                }
                c.iter().map(|(_, v)| sum(v)).sum()
            }
            Tag::List(l) => l.0.iter().map(sum).sum(),
            _ => 0,
        }
    }
    let read = |data: &[u8]| {
        let mut input = data;
        hybrid_nbt::read::read_network(&mut input, &mut hybrid_nbt::Budget::record(data.len()))
            .ok()
            .flatten()
            .map_or(0, |t| sum(&t))
    };
    let mut total = 0;
    for x in -2..4 {
        for z in -2..3 {
            let chunk = ChunkPos::new(x, z);
            total += level
                .chunks
                .stored_entities(chunk)
                .iter()
                .map(|b| read(b))
                .sum::<i64>();
            total += level
                .chunks
                .stored_block_entities(chunk)
                .unwrap_or(&[])
                .iter()
                .map(|d| read(&d.nbt))
                .sum::<i64>();
        }
    }
    total
}

/// Replacing an entity's kind data whole marks it: a new or cloned `Tracked` starts marked.
#[test]
fn whole_replacement_marks_the_record() {
    let mut level = flat_level();
    let item = spawn(
        &mut level,
        "{id:\"minecraft:item\",Pos:[20.5d,-60.0d,4.5d],UUID:[I;5,6,7,8],\
         Item:{id:\"minecraft:diamond\",count:3}}",
    );
    level.save_cut(&inline_fork);
    let copy = level.entities.item(item).expect("item").clone();
    if let Some(data) = level.entities.item_mut(item) {
        *data = copy;
    }
    assert_eq!(marked(&level), [ChunkPos::new(1, 0)]);
    let taken = level
        .entities
        .item_mut(item)
        .map(|d| std::mem::take(&mut d.stack));
    level.save_cut(&inline_fork);
    assert!(taken.is_some());
    assert!(level.cut_divergence().is_none());
}

/// Moving two written fields between entities without touching their values (`mem::swap` of
/// the wrappers) sets no bit: the shadow check finds it.
#[test]
fn swapped_wrappers_are_found_by_the_shadow_check() {
    let mut level = flat_level();
    let a = spawn(
        &mut level,
        "{id:\"minecraft:item\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,1,1,1],\
         Item:{id:\"minecraft:diamond\",count:3}}",
    );
    let b = spawn(
        &mut level,
        "{id:\"minecraft:item\",Pos:[20.5d,-60.0d,4.5d],UUID:[I;2,2,2,2],\
         Item:{id:\"minecraft:diamond\",count:9}}",
    );
    level.save_cut(&inline_fork);
    let mut held = crate::state::cut::Tracked::new(crate::item::ItemStack::EMPTY);
    held.clean();
    for id in [a, b, a] {
        if let Some(d) = level.entities.item_mut(id) {
            std::mem::swap(&mut d.stack, &mut held);
        }
    }
    assert_eq!(marked(&level).len(), 0);
    assert!(level.cut_divergence().is_some());
}

/// After a cut no record stays marked: a kind whose data counts as always changed (an
/// untracked stack or compound) would put every chunk with it into every cut.
#[test]
fn written_records_of_every_kind_are_clean() {
    let mut level = flat_level();
    let kinds = [
        "pig",
        "item",
        "chest_minecart",
        "hopper_minecart",
        "oak_chest_boat",
        "armor_stand",
        "arrow",
        "trident",
        "villager",
        "allay",
        "horse",
        "llama",
        "tnt",
        "experience_orb",
        "item_display",
        "block_display",
        "area_effect_cloud",
        "snowball",
        "zombie",
        "skeleton",
        "enderman",
        "piglin",
        "pillager",
        "fox",
        "sheep",
        "goat",
        "chicken",
        "falling_block",
        "fireball",
        "wither_skull",
        "end_crystal",
        "interaction",
        "text_display",
    ];
    let mut loaded = 0;
    for (i, kind) in kinds.iter().enumerate() {
        let (x, z) = (1 + i % 14, 1 + i / 14 * 4);
        let snbt = format!(
            "{{id:\"minecraft:{kind}\",Pos:[{x}.5d,-60.0d,{z}.5d],UUID:[I;3,3,{i},3],\
             Item:{{id:\"minecraft:diamond\",count:2}}}}"
        );
        let nbt = hybrid_nbt::snbt::parse_compound(&snbt).expect("snbt");
        loaded += usize::from(level.load_entity(nbt));
    }
    assert!(loaded > 25, "{loaded} kinds loaded");
    level.save_cut(&inline_fork);
    assert_eq!(marked(&level).len(), 0, "{:?}", level.entities.cut_chunks());
}

fn record(snbt: &str) -> std::sync::Arc<[u8]> {
    let nbt = hybrid_nbt::snbt::parse_compound(snbt).expect("snbt");
    let mut out = Vec::new();
    hybrid_nbt::write::write_network_compound(&nbt, &mut out).expect("write");
    out.into()
}

/// A record whose load changes what the chunk holds (here a duplicate UUID discarded) is not
/// what the record says: the next cut rewrites it, as a full one would, so the stale copy
/// does not stay in the journal.
#[test]
fn records_changed_by_their_load_go_into_the_cut() {
    let mut level = flat_level();
    let a = ChunkPos::new(0, 0);
    let item = |x: f64, count: i32| {
        record(&format!(
            "{{id:\"minecraft:item\",Pos:[{x}d,-60.0d,4.5d],UUID:[I;1,2,3,4],\
             Item:{{id:\"minecraft:diamond\",count:{count}}}}}"
        ))
    };
    level
        .chunks
        .set_stored_entities(a, vec![item(4.5, 3), item(5.5, 5)]);
    level.load_entities(a);
    assert_eq!(level.entities.store.ids().count(), 1);
    assert_eq!(marked(&level), [a], "the discarded duplicate");
    level.save_cut(&inline_fork);
    assert_eq!(level.chunks.stored_entities(a).len(), 1);
}

/// [`records_changed_by_their_load_go_into_the_cut`] of an entity that lies in another chunk
/// than its record: it is written into that chunk and leaves the record's.
#[test]
fn a_record_whose_entity_lies_elsewhere_goes_into_the_cut() {
    let (a, b) = (ChunkPos::new(0, 0), ChunkPos::new(1, 0));
    let item = record(
        "{id:\"minecraft:item\",Pos:[20.5d,-60.0d,4.5d],UUID:[I;1,2,3,4],\
         Item:{id:\"minecraft:diamond\",count:3}}",
    );
    let mut level = flat_level();
    level.chunks.set_stored_entities(a, vec![item]);
    level.load_entities(a);
    assert_eq!(marked(&level), [a, b], "the entity left the record's chunk");
    level.save_cut(&inline_fork);
    assert_eq!(level.chunks.stored_entities(a).len(), 0);
    assert_eq!(level.chunks.stored_entities(b).len(), 1);
}

/// A player's side tables never mark a chunk: no chunk record holds the player, whose data
/// is written whole at every cut.
#[test]
fn player_changes_mark_no_chunk() {
    let mut level = flat_level();
    let player = crate::block::spawner_tests::add_player(
        &mut level,
        Vec3::new(4.5, -60.0, 4.5),
        hybrid_config::GameMode::Survival,
    );
    level.save_cut(&inline_fork);
    assert!(level.entities.add_tag(player, "x"));
    assert_eq!(marked(&level).len(), 0);
    level.save_cut(&inline_fork);
    assert_eq!(marked(&level).len(), 0);
}

/// A chunk's last chest goes and drops its items: the cut writes the chunk's now empty block
/// entity list with the dropped items, so no stored chest keeps a copy of them.
#[test]
fn the_last_removed_block_entity_goes_into_the_cut() {
    use crate::level::block_entity::BlockEntity;
    let mut level = flat_level();
    let pos = BlockPos::new(3, -60, 3);
    let chest = hybrid_data::block::ids::CHEST.default_state();
    assert!(level.set_block(pos, chest, crate::update::ALL));
    if let Some(BlockEntity::Container(c)) = level.block_entities.get_mut(pos) {
        c.items[0] = crate::item::ItemStack::new(hybrid_data::item::ids::DIAMOND.0, 5);
    }
    level.save_cut(&inline_fork);
    assert_eq!(stored_diamonds(&level), 5);
    let air = hybrid_data::block::ids::AIR.default_state();
    assert!(level.set_block(pos, air, crate::update::ALL));
    assert!(level.block_entities.get(pos).is_none());
    assert_eq!(
        live_diamonds(&level, &[pos]),
        5,
        "the chest dropped its items"
    );
    level.save_cut(&inline_fork);
    assert_eq!(stored_diamonds(&level), 5);
    assert_eq!(
        level
            .chunks
            .stored_block_entities(ChunkPos::new(0, 0))
            .map(<[_]>::len),
        Some(0)
    );
}

/// `storage.journal-cut = "full"` writes every record at every cut, moves inside a chunk too,
/// and leaves no mark behind.
#[test]
fn full_mode_writes_every_record() {
    let mut level = flat_level();
    level.set_journal_cut(hybrid_config::JournalCut::Full, false);
    let pig = spawn(
        &mut level,
        "{id:\"minecraft:pig\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,2,3,4]}",
    );
    level.save_cut(&inline_fork);
    let stored = level.chunks.stored_entities(ChunkPos::new(0, 0)).to_vec();
    if let Some(mut e) = level.entities.store.get_mut(pig) {
        e.set_pos(Vec3::new(6.5, -60.0, 6.5));
    }
    level.save_cut(&inline_fork);
    assert_ne!(
        level.chunks.stored_entities(ChunkPos::new(0, 0)),
        &stored[..]
    );
    assert_eq!(marked(&level).len(), 0);
    level.start_record_round();
    assert_eq!(level.record_cut.round.len(), 0);
}

/// The stored records of `chunk` with `edit` applied to each record's compound.
fn rewrite_stored(level: &mut Level, chunk: ChunkPos, edit: impl Fn(&mut hybrid_nbt::Compound)) {
    let records: Vec<std::sync::Arc<[u8]>> = level
        .chunks
        .stored_entities(chunk)
        .iter()
        .map(|data| {
            let mut input = &data[..];
            let budget = &mut hybrid_nbt::Budget::record(data.len());
            let Ok(Some(hybrid_nbt::Tag::Compound(mut nbt))) =
                hybrid_nbt::read::read_network(&mut input, budget)
            else {
                panic!("stored record unreadable");
            };
            edit(&mut nbt);
            let mut out = Vec::new();
            hybrid_nbt::write::write_network_compound(&nbt, &mut out).expect("write");
            out.into()
        })
        .collect();
    level.chunks.set_stored_entities(chunk, records);
}

/// The main hand item's components of a stored mob record.
fn mainhand_components(nbt: &mut hybrid_nbt::Compound) -> &mut hybrid_nbt::Compound {
    use hybrid_nbt::Tag;
    let Some(Tag::Compound(equipment)) = nbt.get_mut("equipment") else {
        panic!("no equipment");
    };
    let Some(Tag::Compound(hand)) = equipment.get_mut("mainhand") else {
        panic!("no main hand");
    };
    let Some(Tag::Compound(components)) = hand.get_mut("components") else {
        panic!("no components");
    };
    components
}

const ARMED_ZOMBIE: &str = "{id:\"minecraft:zombie\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;3,1,4,1],\
     Tags:[\"a\",\"b\",\"c\"],equipment:{mainhand:{id:\"minecraft:diamond_sword\",count:1,\
     components:{\"minecraft:damage\":5,\"minecraft:custom_name\":\"Excalibur\",\
     \"minecraft:repair_cost\":3,\"minecraft:lore\":[\"old\",\"sharp\"],\
     \"minecraft:enchantments\":{\"minecraft:sharpness\":5,\"minecraft:unbreaking\":2}}}}}";

/// A mob's held item with several components, written in another key order (and its tags in
/// another order) than the live record serializes: the same record, no divergence, and the
/// cut's shadow check (a debug assertion) passes.
#[test]
fn shadow_check_ignores_component_order() {
    let mut level = flat_level();
    spawn(&mut level, ARMED_ZOMBIE);
    level.save_cut(&inline_fork);
    let chunk = ChunkPos::new(0, 0);
    let written = level.chunks.stored_entities(chunk).to_vec();
    rewrite_stored(&mut level, chunk, |nbt| {
        let components = mainhand_components(nbt);
        let mut entries: Vec<(String, hybrid_nbt::Tag)> =
            std::mem::take(components).into_entries().collect();
        entries.reverse();
        for (_, value) in &mut entries {
            if let hybrid_nbt::Tag::Compound(inner) = value {
                let mut inner_entries: Vec<_> = std::mem::take(inner).into_entries().collect();
                inner_entries.reverse();
                *inner = hybrid_nbt::Compound::from_unique(inner_entries);
            }
        }
        *components = hybrid_nbt::Compound::from_unique(entries);
        if let Some(hybrid_nbt::Tag::List(tags)) = nbt.get_mut("Tags") {
            tags.0.reverse();
        }
    });
    assert_ne!(level.chunks.stored_entities(chunk), &written[..]);
    assert!(level.cut_divergence().is_none());
    level.save_cut(&inline_fork);
}

/// A real difference inside a held item's components is still found.
#[test]
fn shadow_check_finds_a_changed_component() {
    let mut level = flat_level();
    spawn(&mut level, ARMED_ZOMBIE);
    level.save_cut(&inline_fork);
    rewrite_stored(&mut level, ChunkPos::new(0, 0), |nbt| {
        mainhand_components(nbt).insert("minecraft:damage", hybrid_nbt::Tag::Int(6));
    });
    let found = level.cut_divergence().expect("divergence");
    assert!(found.contains("diamond_sword"), "{found}");
}

/// Entity and block entity records as older versions and other servers wrote them, each set
/// in its own chunk: `(DataVersion or None for the current one, entities, block entities)`.
/// Block entities stand on their own block unless the record says otherwise.
const FOREIGN_RECORDS: &[(Option<i32>, &[&str], &[&str])] = &[
    // 1.20.4: `Count`, `tag`, `HandItems`/`ArmorItems`, JSON names, the boat's `Type`.
    (
        Some(3700),
        &[
            "{id:\"minecraft:zombie\",Pos:[2.5d,-60.0d,2.5d],UUID:[I;20,1,1,1],CustomName:'\"Zed\"',\
             HandItems:[{id:\"minecraft:diamond_sword\",Count:1b,tag:{display:{Name:'{\"text\":\"Excalibur\"}'},\
             Enchantments:[{id:\"minecraft:sharpness\",lvl:5s}]}},{}],\
             ArmorItems:[{},{},{},{id:\"minecraft:iron_helmet\",Count:1b}]}",
            "{id:\"minecraft:strider\",Pos:[6.5d,-60.0d,2.5d],UUID:[I;20,2,1,1],Saddle:1b,\
             Passengers:[{id:\"minecraft:zombified_piglin\",Pos:[6.5d,-59.0d,2.5d],UUID:[I;20,2,2,1],\
             HandItems:[{id:\"minecraft:warped_fungus_on_a_stick\",Count:1b},{}]}]}",
            "{id:\"minecraft:boat\",Type:\"oak\",Pos:[10.5d,-60.0d,2.5d],UUID:[I;20,3,1,1],\
             Passengers:[{id:\"minecraft:pig\",Pos:[10.5d,-60.0d,2.5d],UUID:[I;20,3,2,1],Saddle:1b}]}",
            "{id:\"minecraft:chest_minecart\",Pos:[2.5d,-60.0d,8.5d],UUID:[I;20,4,1,1],\
             Items:[{Slot:0b,id:\"minecraft:carrot\",Count:5b},\
             {Slot:4b,id:\"minecraft:shulker_box\",Count:1b,tag:{BlockEntityTag:{Items:[\
             {Slot:0b,id:\"minecraft:diamond\",Count:7b}]}}}]}",
            "{id:\"minecraft:item\",Pos:[6.5d,-60.0d,8.5d],UUID:[I;20,5,1,1],\
             Item:{id:\"minecraft:written_book\",Count:1b,tag:{title:\"T\",author:\"A\",pages:['\"p\"']}}}",
        ],
        &[
            "{id:\"minecraft:chest\",x:2,y:-60,z:12,CustomName:'{\"text\":\"Box\"}',\
             Items:[{Slot:0b,id:\"minecraft:diamond_sword\",Count:1b,tag:{display:{Name:'{\"text\":\"Excalibur\"}'},\
             Enchantments:[{id:\"minecraft:sharpness\",lvl:5s}]}}]}",
            "{id:\"minecraft:barrel\",x:4,y:-60,z:12,LootTable:\"minecraft:chests/simple_dungeon\",\
             LootTableSeed:7L,Items:[{Slot:3b,id:\"minecraft:carrot\",Count:5b}]}",
            "{id:\"minecraft:furnace\",x:6,y:-60,z:12,BurnTime:0s,CookTime:0s,CookTimeTotal:200s,\
             Items:[{Slot:0b,id:\"minecraft:iron_ore\",Count:3b}]}",
        ],
    ),
    // 1.21.4: components with JSON text, `enchantments.levels`, `HandItems` before
    // `equipment`, a strider jockey.
    (
        Some(4189),
        &[
            "{id:\"minecraft:strider\",Pos:[2.5d,-60.0d,2.5d],UUID:[I;21,1,1,1],saddle:1b,\
             Passengers:[{id:\"minecraft:zombified_piglin\",Pos:[2.5d,-59.0d,2.5d],UUID:[I;21,1,2,1],\
             HandItems:[{id:\"minecraft:warped_fungus_on_a_stick\",count:1},{}],ArmorItems:[{},{},{},{}]}]}",
            "{id:\"minecraft:armor_stand\",Pos:[6.5d,-60.0d,2.5d],UUID:[I;21,2,1,1],\
             HandItems:[{id:\"minecraft:diamond_sword\",count:1,components:{\
             \"minecraft:custom_name\":'{\"text\":\"Excalibur\"}',\
             \"minecraft:enchantments\":{levels:{\"minecraft:sharpness\":5}}}},{}],\
             ArmorItems:[{},{},{},{id:\"minecraft:diamond_helmet\",count:1}]}",
            "{id:\"minecraft:oak_chest_boat\",Pos:[10.5d,-60.0d,2.5d],UUID:[I;21,3,1,1],\
             Items:[{Slot:1b,id:\"minecraft:emerald\",count:9}],\
             Passengers:[{id:\"minecraft:villager\",Pos:[10.5d,-60.0d,2.5d],UUID:[I;21,3,2,1],\
             Inventory:[{id:\"minecraft:wheat\",count:4}]}]}",
            "{id:\"minecraft:horse\",Pos:[2.5d,-60.0d,8.5d],UUID:[I;21,4,1,1],Tame:1b,\
             SaddleItem:{id:\"minecraft:saddle\",count:1},ArmorItems:[{},{},{},{}],\
             body_armor_item:{id:\"minecraft:iron_horse_armor\",count:1}}",
        ],
        &[
            "{id:\"minecraft:chest\",x:2,y:-60,z:12,Items:[{Slot:0b,id:\"minecraft:diamond_sword\",count:1,\
             components:{\"minecraft:custom_name\":'{\"text\":\"Excalibur\"}',\
             \"minecraft:enchantments\":{levels:{\"minecraft:sharpness\":5}}}}]}",
            "{id:\"minecraft:hopper\",x:4,y:-60,z:12,TransferCooldown:0,\
             Items:[{Slot:2b,id:\"minecraft:carrot\",count:2}]}",
        ],
    ),
    // The current version as Paper writes it: its own keys, a loot table chest that still
    // lists items, a block entity whose block is something else now.
    (
        None,
        &[
            "{id:\"minecraft:hopper_minecart\",Pos:[2.5d,-60.0d,2.5d],UUID:[I;26,1,1,1],\
             \"Paper.Origin\":[2.5d,-60.0d,2.5d],\"Paper.SpawnReason\":\"DEFAULT\",\"Spigot.ticksLived\":40,\
             BukkitValues:{\"test:k\":\"v\"},Items:[{Slot:0b,id:\"minecraft:diamond\",count:3}]}",
            "{id:\"minecraft:pig\",Pos:[6.5d,-60.0d,2.5d],UUID:[I;26,2,1,1],\"Paper.Origin\":[6.5d,-60.0d,2.5d],\
             equipment:{saddle:{id:\"minecraft:saddle\",count:1}},\
             Passengers:[{id:\"minecraft:skeleton\",Pos:[6.5d,-59.0d,2.5d],UUID:[I;26,2,2,1],\
             \"Paper.SpawnReason\":\"JOCKEY\",equipment:{mainhand:{id:\"minecraft:bow\",count:1}}}]}",
        ],
        &[
            "{id:\"minecraft:barrel\",x:2,y:-60,z:12,LootTable:\"minecraft:chests/simple_dungeon\",\
             LootTableSeed:7L,Items:[{Slot:3b,id:\"minecraft:carrot\",count:5}]}",
            "{id:\"minecraft:chest\",x:4,y:-60,z:12,stone:1b,Items:[{Slot:0b,id:\"minecraft:carrot\",count:1}]}",
            "{id:\"minecraft:chest\",x:6,y:-60,z:12,\"Paper.Lootable\":{},PublicBukkitValues:{\"test:k\":\"v\"},\
             Items:[{Slot:0b,id:\"minecraft:diamond\",count:4,components:{\"minecraft:custom_name\":\"Excalibur\"}}]}",
        ],
    ),
];

/// The records of `entities` and `block_entities` as a world of `version` keeps them in
/// `chunk` (upgraded like a world import), with the blocks placed but nothing live.
fn foreign_records(
    level: &mut Level,
    chunk: ChunkPos,
    version: Option<i32>,
    entities: &[&str],
    block_entities: &[&str],
) -> (
    Vec<std::sync::Arc<[u8]>>,
    Vec<hybrid_chunk::slots::BlockEntityData>,
) {
    use hybrid_nbt::{Compound, List, Tag};
    let parse = |snbt: &str| hybrid_nbt::snbt::parse_compound(snbt).expect("snbt");
    let shift = |nbt: &mut Compound, key: &str, by: i32| {
        if let Some(Tag::Int(v)) = nbt.get_mut(key) {
            *v += by;
        }
    };
    let mut ents = Compound::new();
    let mut bes = Compound::new();
    let list = |tags: Vec<Compound>| Tag::List(List(tags.into_iter().map(Tag::Compound).collect()));
    ents.insert(
        "Entities",
        list(
            entities
                .iter()
                .map(|s| {
                    let mut nbt = parse(s);
                    if let Some(Tag::List(pos)) = nbt.get_mut("Pos")
                        && let Some(Tag::Double(x)) = pos.0.first_mut()
                    {
                        *x += f64::from(chunk.x * 16);
                    }
                    nbt
                })
                .collect(),
        ),
    );
    bes.insert(
        "block_entities",
        list(
            block_entities
                .iter()
                .map(|s| {
                    let mut nbt = parse(s);
                    shift(&mut nbt, "x", chunk.x * 16);
                    nbt
                })
                .collect(),
        ),
    );
    if let Some(version) = version {
        ents.insert("DataVersion", Tag::Int(version));
        bes.insert("DataVersion", Tag::Int(version));
        hybrid_datafix::upgrade_entity_chunk(&mut ents);
        hybrid_datafix::upgrade_chunk(&mut bes, "minecraft:overworld");
    }
    let encode = |nbt: &Compound| {
        let mut out = Vec::new();
        hybrid_nbt::write::write_network_compound(nbt, &mut out).expect("write");
        out
    };
    let records = match ents.remove("Entities") {
        Some(Tag::List(l)) => {
            l.0.iter()
                .filter_map(Tag::as_compound)
                .map(|c| encode(c).into())
                .collect()
        }
        _ => Vec::new(),
    };
    let mut stored = Vec::new();
    if let Some(Tag::List(l)) = bes.remove("block_entities") {
        for nbt in l.0.iter().filter_map(Tag::as_compound) {
            let int = |k: &str| nbt.get(k).and_then(Tag::as_i64).expect("coordinate") as i32;
            let pos = BlockPos::new(int("x"), int("y"), int("z"));
            let Some(Tag::String(id)) = nbt.get("id") else {
                panic!("block entity without id");
            };
            let block = if nbt.get("stone").is_some() {
                "minecraft:stone".to_owned()
            } else {
                id.clone()
            };
            let state = hybrid_data::block::BlockId::by_name(&block)
                .expect("block")
                .default_state();
            assert!(level.set_block(pos, state, crate::update::ALL));
            level.block_entities.remove(pos);
            stored.push(hybrid_chunk::slots::BlockEntityData {
                pos,
                kind: hybrid_data::registry::BLOCK_ENTITY_TYPE.id(id),
                nbt: encode(nbt).into(),
            });
        }
    }
    (records, stored)
}

/// Records written by older versions and by Paper: their load can change what a full write
/// writes (the upgrade keeps `HandItems` next to `equipment`, a name becomes plain text, a
/// loot table chest drops its listed items, a block entity whose block changed goes). The
/// chunk stays marked after the load, the cut writes it, agrees with a full one (the shadow
/// check fails the test otherwise) and stores exactly what a full write stores.
#[test]
fn loaded_records_of_other_versions_go_into_the_cut() {
    let mut level = flat_level();
    let chunks: Vec<ChunkPos> = (0..FOREIGN_RECORDS.len())
        .map(|i| ChunkPos::new(i as i32, 0))
        .collect();
    let records: Vec<_> = chunks
        .iter()
        .zip(FOREIGN_RECORDS)
        .map(|(&chunk, &(version, entities, block_entities))| {
            foreign_records(&mut level, chunk, version, entities, block_entities)
        })
        .collect();
    level.save_cut(&inline_fork);
    for (&chunk, (entities, block_entities)) in chunks.iter().zip(records) {
        *level.chunks.block_entities_mut(chunk).expect("full chunk") = block_entities;
        level.chunks.set_stored_entities(chunk, entities);
    }
    assert_eq!(marked(&level).len(), 0);
    assert_eq!(level.block_entities.cut_chunks().len(), 0);
    for &chunk in &chunks {
        level.load_block_entities(chunk);
        level.load_entities(chunk);
    }
    for &chunk in &chunks {
        assert!(marked(&level).contains(&chunk), "{chunk:?} entities");
        assert!(
            level.block_entities.cut_chunks().contains(&chunk),
            "{chunk:?} block entities"
        );
    }
    level.save_cut(&inline_fork);
    assert!(level.cut_divergence().is_none());
    for &chunk in &chunks {
        let (full, _) = level.entity_list(chunk).expect("entities");
        assert_eq!(level.chunks.stored_entities(chunk), &full[..], "{chunk:?}");
        let full = level.block_entity_list(chunk).expect("block entities");
        let stored = level.chunks.stored_block_entities(chunk).expect("stored");
        assert_eq!(stored.len(), full.len(), "{chunk:?}");
        for (a, b) in stored.iter().zip(&full) {
            assert!(
                a.pos == b.pos && a.kind == b.kind && a.nbt == b.nbt,
                "{chunk:?}"
            );
        }
    }
    // Nothing got lost on the way: the held fungus of both jockeys, the named swords.
    let text = |chunk: ChunkPos| {
        let mut lines =
            super::cut::project_records(level.chunks.stored_entities(chunk).iter().map(|b| &b[..]));
        lines.extend(super::cut::project_records(
            level
                .chunks
                .stored_block_entities(chunk)
                .unwrap_or(&[])
                .iter()
                .map(|d| &d.nbt[..]),
        ));
        lines.join("\n")
    };
    for chunk in &chunks[..2] {
        let text = text(*chunk);
        assert!(
            text.contains("equipment.mainhand item minecraft:warped_fungus_on_a_stick"),
            "{text}"
        );
        assert!(text.contains("Excalibur"), "{text}");
        assert!(!text.contains("HandItems"), "{text}");
    }
}
