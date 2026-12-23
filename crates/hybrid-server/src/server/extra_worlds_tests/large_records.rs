//! Records larger than Vanilla's NBT file quota (100 MiB) are saved and loaded like every other
//! one, with everything around them: after a stop, and after a crash behind the last save.

use super::*;
use hybrid_base::BlockPos;
use hybrid_block::StateExt;
use hybrid_data::block::ids::{CHEST, GLASS};
use hybrid_game::inventory::PlayerInventory;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_plugin_host::GlobalWorlds;
use hybrid_storage::player_data::PlayerFiles;
use hybrid_storage::player_data::PlayerRecordStore;

/// Shulker boxes with `ITEMS` stacks of `LARGE` bytes each: together above the quota.
const SLOTS: i8 = 5;
const ITEMS: i32 = 11;
const LARGE: usize = 2_000_000;
const CHEST_AT: BlockPos = BlockPos::new(8, 100, 8);
/// In a chunk of its own.
const GLASS_AT: BlockPos = BlockPos::new(24, 100, 8);
const PLAYERS: [u128; 2] = [0x61, 0x62];

/// The stacks of a container or inventory list: full shulker boxes.
fn stacks() -> List {
    let large = |slot: i32| {
        let data = Compound::new().with("data", Tag::ByteArray(vec![1; LARGE]));
        let item = Compound::new()
            .with("id", "minecraft:stone")
            .with("count", 1)
            .with(
                "components",
                Compound::new().with("minecraft:custom_data", data),
            );
        Tag::Compound(Compound::new().with("slot", slot).with("item", item))
    };
    let content = List((0..ITEMS).map(large).collect());
    let shulker = |slot: i8| {
        let components = Compound::new().with("minecraft:container", content.clone());
        Compound::new()
            .with("Slot", slot)
            .with("id", "minecraft:shulker_box")
            .with("count", 1)
            .with("components", components)
    };
    List((0..SLOTS).map(|s| Tag::Compound(shulker(s))).collect())
}

/// How many large stacks the shulker boxes in `items` hold.
fn large_items(items: Option<&Tag>) -> usize {
    let list = |tag: Option<&Tag>| match tag {
        Some(Tag::List(List(items))) => items
            .iter()
            .filter_map(|i| i.as_compound().cloned())
            .collect(),
        _ => Vec::new(),
    };
    let component = |item: &Compound, name: &str| {
        let components = item.get("components")?.as_compound()?;
        components.get(name).cloned()
    };
    list(items)
        .iter()
        .flat_map(|shulker| list(component(shulker, "minecraft:container").as_ref()))
        .filter(|entry| {
            let data = entry
                .get("item")
                .and_then(Tag::as_compound)
                .and_then(|item| component(item, "minecraft:custom_data"));
            let data = data.as_ref().and_then(|d| d.as_compound()?.get("data"));
            matches!(data, Some(Tag::ByteArray(bytes)) if bytes.len() == LARGE)
        })
        .count()
}

fn with_overworld<T>(server: &mut Server, run: impl FnOnce(&mut ServerWorld) -> T) -> T {
    let mut worlds = lent::LentWorlds::new(server);
    worlds.lend();
    run(worlds.world(0).unwrap())
}

fn assert_saved(dir: &Path, toml: &str, case: &str) {
    let mut server = start_in(dir, toml);
    with_overworld(&mut server, |world| {
        let level = world.level_mut();
        level.load_chunk(CHEST_AT.chunk());
        level.load_chunk(GLASS_AT.chunk());
        assert!(
            !level.chunks.blocked_by_refusal(CHEST_AT.chunk()),
            "{case}: the chunk is refused"
        );
        assert!(level.block(CHEST_AT).is(CHEST), "{case}: the block");
        let chest = level.block_entity_nbt(CHEST_AT).unwrap_or_default();
        assert_eq!(large_items(chest.get("Items")), 55, "{case}: the chest");
        assert!(level.block(GLASS_AT).is(GLASS), "{case}: the other chunk");
    });
    server.shutdown();
    let players = PlayerFiles::new(&dir.join("world"));
    let [large, other] = PLAYERS.map(|id| players.read_data(id).unwrap().unwrap());
    assert_eq!(
        large_items(large.get("Inventory")),
        55,
        "{case}: the player"
    );
    assert_eq!(
        other.get("XpLevel"),
        Some(&Tag::Int(7)),
        "{case}: the other"
    );
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

fn large_records_are_saved_with_everything_else(format: &str) {
    let toml = format!("[storage]\nworld-format = \"{format}\"\n");
    let (dir, mut server) = start(&format!("large-records-{format}"), &toml);
    server.set_pause_when_empty(0);
    server.ticks_until_autosave = i64::MAX;
    let _inbounds = ["Large", "Other"]
        .iter()
        .zip(PLAYERS)
        .map(|(name, id)| server.join_unread(name, id, None, 2))
        .collect::<Vec<_>>();
    for id in PLAYERS {
        server.step_until_held(WorldId(0), id);
    }
    with_overworld(&mut server, |world| {
        let level = world.level_mut();
        level.load_chunk(CHEST_AT.chunk());
        level.load_chunk(GLASS_AT.chunk());
        level.set_block_and_update(CHEST_AT, CHEST.default_state());
        let items = Compound::new().with("Items", stacks());
        assert!(level.load_block_entity_nbt(CHEST_AT, &items));
        let chest = level.block_entity_nbt(CHEST_AT).unwrap();
        assert_eq!(large_items(chest.get("Items")), 55, "the chest holds them");
        level.set_block_and_update(GLASS_AT, GLASS.default_state());

        let inventory = PlayerInventory::load(&Compound::new().with("Inventory", stacks()));
        let entities = &mut level.entities;
        let [large, other] = PLAYERS.map(|id| entities.player_by_uuid(id).unwrap());
        let held = &mut entities.player_mut(large).unwrap().inventory;
        for (slot, item) in inventory.items.iter().enumerate().take(5) {
            held.items[slot] = item.clone();
        }
        entities.player_mut(other).unwrap().survival.xp.level = 7;
    });

    let (done, result) = std::sync::mpsc::channel();
    server.save_everything(true, true, Some(Box::new(move |ok| done.send(ok).unwrap())));
    let deadline = Instant::now() + WAIT;
    let saved = loop {
        if let Ok(ok) = result.try_recv() {
            break ok;
        }
        assert!(Instant::now() < deadline, "save did not finish");
        server.step_once();
    };
    assert!(saved, "{format}: save-all");
    // A crash now: the files as they are, without a stop.
    let crashed = dir.join("crashed");
    copy_dir(&dir.join("world"), &crashed.join("world"));
    server.shutdown();
    assert_saved(&crashed, &toml, &format!("{format} after a crash"));
    assert_saved(&dir, &toml, &format!("{format} after a stop"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn large_records_are_saved_with_everything_else_anvil() {
    large_records_are_saved_with_everything_else("anvil");
}

#[test]
fn large_records_are_saved_with_everything_else_hybrid() {
    large_records_are_saved_with_everything_else("hybrid");
}

/// A player file that can be neither read nor written does not hold back the other players and
/// the chunks, and the stop says that not everything is saved.
#[test]
fn a_failed_file_holds_nothing_else_back() {
    let (dir, mut server) = start("failed-file", "");
    let _inbounds = ["Broken", "Other"]
        .iter()
        .zip(PLAYERS)
        .map(|(name, id)| server.join_unread(name, id, None, 2))
        .collect::<Vec<_>>();
    for id in PLAYERS {
        server.step_until_held(WorldId(0), id);
    }
    let path = dir.join("world/players/data").join(format!(
        "{}.dat",
        hybrid_storage::player_data::uuid_string(PLAYERS[0])
    ));
    server.global.world.level.writer().flush();
    let _ = fs::remove_file(&path);
    fs::create_dir_all(&path).unwrap();
    with_overworld(&mut server, |world| {
        let level = world.level_mut();
        level.load_chunk(GLASS_AT.chunk());
        level.set_block_and_update(GLASS_AT, GLASS.default_state());
        let entities = &mut level.entities;
        for id in PLAYERS {
            let id = entities.player_by_uuid(id).unwrap();
            entities.player_mut(id).unwrap().survival.xp.level = 7;
        }
    });
    let (_, saved) = server.shutdown_keeping(false);
    assert!(
        !saved,
        "the stop knows of the player that is not in its file"
    );

    fs::remove_dir(&path).unwrap();
    let mut server = start_in(&dir, "");
    with_overworld(&mut server, |world| {
        let level = world.level_mut();
        level.load_chunk(GLASS_AT.chunk());
        assert!(level.block(GLASS_AT).is(GLASS));
    });
    let (_, saved) = server.shutdown_keeping(false);
    assert!(saved);
    let players = PlayerFiles::new(&dir.join("world"));
    let data = players.read_data(PLAYERS[1]).unwrap().unwrap();
    assert_eq!(data.get("XpLevel"), Some(&Tag::Int(7)));
    let _ = fs::remove_dir_all(&dir);
}
