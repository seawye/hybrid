//! What a panic leaves of the worlds, and starts on folders that must not be touched.

use super::*;
use hybrid_base::BlockPos;
use hybrid_block::StateExt;
use hybrid_data::block::ids::GLASS;
use hybrid_nbt::Tag;
use hybrid_storage::player_data::{PlayerFiles, PlayerFilesProvider, PlayerRecordStore};

const PLAYER: u128 = 0x71;
const STAND: u128 = 0x1_0000_0002_0000_0003_0000_0004;

fn save_and_wait(server: &mut Server) {
    let (done, result) = std::sync::mpsc::channel();
    server.save_everything(true, true, Some(Box::new(move |ok| done.send(ok).unwrap())));
    let deadline = Instant::now() + WAIT;
    let saved = loop {
        if let Ok(saved) = result.try_recv() {
            break saved;
        }
        assert!(Instant::now() < deadline, "save did not finish");
        server.step_once();
    };
    assert!(saved);
}

/// Runs `task` in the overworld and waits for it.
fn in_overworld<T: Send + 'static>(
    server: &mut Server,
    task: impl FnOnce(&mut ServerWorld) -> T + Send + 'static,
) -> T {
    let (done, result) = std::sync::mpsc::channel();
    server.run_in_world(WorldId(0), Box::new(move |w| drop(done.send(task(w)))));
    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(result) = result.try_recv() {
            return result;
        }
        assert!(Instant::now() < deadline, "the task did not run");
        std::thread::yield_now();
    }
}

fn set_xp(world: &mut ServerWorld, xp: i32) -> hybrid_base::Vec3 {
    let entities = &mut world.level_mut().entities;
    let id = entities.player_by_uuid(PLAYER).unwrap();
    entities.player_mut(id).unwrap().survival.xp.level = xp;
    entities.store.get(id).unwrap().pos()
}

/// A panic while a phase has the entities out of the level: the world, its entities and its
/// players all keep their last save.
fn a_crash_keeps_the_last_save(name: &str, parallel: bool, journal: bool) {
    let toml = format!("[performance.tick]\nparallel-dimensions = {parallel}\n");
    let dir = new_dir(&format!("crash-{name}"));
    start_in(&dir, &toml).shutdown();
    let start = || {
        start_with(&dir, true, |builder| {
            if !journal {
                builder.player_data(Box::new(PlayerFilesProvider)).unwrap();
            }
        })
        .expect("server starts")
    };
    let mut server = start();
    assert_eq!(
        server.global.world.level.writer().journal().is_some(),
        journal
    );
    server.set_pause_when_empty(0);
    server.ticks_until_autosave = i64::MAX;
    let _inbound = server.join_unread("Crash", PLAYER, None, 2);
    let deadline = Instant::now() + WAIT;
    while !in_overworld(&mut server, |world| {
        let entities = world.entities();
        let player = entities.player_by_uuid(PLAYER);
        player.is_some_and(|id| {
            let chunk = entities.store.get(id).unwrap().pos();
            let chunk = BlockPos::containing(chunk.x, 0.0, chunk.z).chunk();
            world.level().entities_loaded(chunk)
        })
    }) {
        assert!(Instant::now() < deadline, "the player did not join");
        server.step_once();
    }
    let at = in_overworld(&mut server, |world| {
        let at = set_xp(world, 7);
        let stand = format!(
            "{{id:\"minecraft:armor_stand\",NoGravity:1b,Pos:[{}d,{}d,{}d],UUID:[I;1,2,3,4]}}",
            at.x, at.y, at.z
        );
        let block = BlockPos::containing(at.x, 200.0, at.z);
        let stand = hybrid_nbt::snbt::parse_compound(&stand).unwrap();
        assert!(world.level_mut().load_entity(stand));
        block
    });
    save_and_wait(&mut server);
    in_overworld(&mut server, move |world| {
        set_xp(world, 9);
        world
            .level_mut()
            .set_block_and_update(at, GLASS.default_state());
    });
    let crash: crate::world::WorldTask = Box::new(|world| {
        let _entities = std::mem::take(&mut world.level_mut().entities);
        std::panic::resume_unwind(Box::new("a crash of the test"));
    });
    // In the global phase of the first tick.
    let crash = Box::new(move |server: &mut Server| server.run_in_world(WorldId(0), crash));
    server.sender.send(ServerMsg::Global(crash)).unwrap();
    assert!(matches!(server.run_or_sleep(), Ended::Exit(1)));

    let players = PlayerFiles::new(&dir.join("world"));
    let data = players.read_data(PLAYER).unwrap().unwrap();
    assert_eq!(data.get("XpLevel"), Some(&Tag::Int(7)));
    let mut server = start();
    in_overworld(&mut server, move |world| {
        let level = world.level_mut();
        level.load_chunk(at.chunk());
        assert!(
            !level.block(at).is(GLASS),
            "the block is newer than the player"
        );
        let stored = level.chunks.stored_entities(at.chunk());
        let stored = stored.iter().filter(|e| {
            let mut budget = hybrid_nbt::Budget::file();
            let nbt = hybrid_nbt::read::read_network(&mut &***e, &mut budget).unwrap();
            let nbt = nbt.unwrap().as_compound().cloned().unwrap();
            nbt.get("UUID") == Some(&Tag::IntArray(vec![1, 2, 3, 4]))
        });
        let store = &level.entities.store;
        let sections = store.sections().in_chunk(at.chunk().x, at.chunk().z);
        let live = sections.filter(|&id| store.get(id).unwrap().uuid() == STAND);
        assert!(stored.count().max(live.count()) == 1, "the entity is gone");
    });
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_crash_keeps_the_last_save_sequential() {
    a_crash_keeps_the_last_save("sequential", false, true);
}

#[test]
fn a_crash_keeps_the_last_save_sequential_without_a_journal() {
    a_crash_keeps_the_last_save("direct", false, false);
}

#[test]
fn a_crash_keeps_the_last_save_parallel() {
    a_crash_keeps_the_last_save("parallel", true, true);
}

#[test]
fn a_crash_keeps_the_last_save_parallel_without_a_journal() {
    a_crash_keeps_the_last_save("parallel-direct", true, false);
}

/// A world folder with a symbolic link is refused before anything is written through it.
#[cfg(unix)]
#[test]
fn a_linked_lock_file_is_not_written() {
    let dir = new_dir("linked-lock");
    start_in(&dir, "").shutdown();
    let target = dir.join("other.txt");
    fs::write(&target, "keep").unwrap();
    let lock = dir.join("world/session.lock");
    fs::remove_file(&lock).unwrap();
    std::os::unix::fs::symlink(&target, &lock).unwrap();
    assert!(start_with(&dir, true, |_| {}).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "keep");
    let _ = fs::remove_dir_all(&dir);
}
