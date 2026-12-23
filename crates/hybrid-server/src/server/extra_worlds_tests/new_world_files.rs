//! The files of a world a plugin creates: there at once, on the disk later, and a power failure
//! between the two leaves a world that loads or none.

use hybrid_plugin_host::GlobalWorlds;

use super::*;

const CREATOR: WorldCreator<'static> = WorldCreator {
    name: "Arena",
    environment: environment::NORMAL,
    generator: "void",
    seed: Some(7),
    structures: false,
    dimension_type: "",
    spawn: Some(([0.0, 80.0, 0.0], 0.0)),
    base: "",
};

#[test]
fn a_new_world_never_waits_for_the_disk() {
    let (dir, mut server) = start("new-world-files", "");
    let folder = dir.join("world/dimensions/minecraft/arena");
    let settings = folder.join("data/minecraft/world_gen_settings.dat");
    let marker = folder.join("hybrid-unfinished-world");
    let writer = server.global.world.level.writer().clone();
    let (release, disk) = std::sync::mpsc::channel::<()>();
    writer.submit(move || {
        let _ = disk.iter().next();
    });
    let started = Instant::now();
    let index = {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        worlds.open_world(&CREATOR, true).unwrap()
    };
    println!("created in {:?}", started.elapsed());
    // All of it with the disk still busy.
    let id = WorldId(u16::try_from(index).unwrap());
    assert!(server.global.world.dimensions.is_loaded(id));
    assert!(folder.join("level.dat").is_file() && settings.is_file());
    assert!(marker.is_file());
    release.send(()).unwrap();
    assert!(writer.barrier());
    assert!(!marker.exists(), "finished once it is on the disk");
    server.shutdown();

    // A power failure before that: the settings never got their contents.
    fs::write(&marker, "").unwrap();
    fs::write(&settings, "").unwrap();
    let mut server = start_in(&dir, "");
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        assert_eq!(worlds.open_world(&CREATOR, false), Err(status::NOT_FOUND));
        worlds.open_world(&CREATOR, true).unwrap();
    }
    server.shutdown();
    assert!(!marker.exists());
    assert!(fs::metadata(&settings).unwrap().len() > 0);
    let _ = fs::remove_dir_all(&dir);
}
