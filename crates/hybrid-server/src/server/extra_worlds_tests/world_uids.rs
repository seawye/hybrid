//! The UUIDs of worlds (`World.getUID`) and Paper's files: taken over, created, and kept on a
//! server that ran before it read them.

use super::*;
use crate::worlds::world_uid::by_name;
use hybrid_nbt::{Compound, Tag};

const PAPER: u128 = 0x7645_8311_55b3_414e_b332_867c_a65a_35e7;
const NOTE: &str = "world/hybrid-world-uuids.json";

fn uid(server: &Server, key: &str) -> u128 {
    let dims = &server.global.world.dimensions;
    dims.uid(dims.world(key).expect("a loaded world"))
}

fn metadata(dir: &Path, name: &str) -> PathBuf {
    dir.join("world/dimensions/minecraft").join(name)
}

fn paper_uid(dir: &Path, name: &str) -> Option<u128> {
    hybrid_storage::read_saved_data(&metadata(dir, name), "paper:metadata")
        .unwrap()
        .map(|d| d.get("uuid").and_then(Tag::as_uuid).unwrap())
}

fn set_paper_uid(dir: &Path, name: &str, uid: u128) {
    let data = Compound::new().with("uuid", Tag::uuid(uid));
    hybrid_storage::write_saved_data(&metadata(dir, name), "paper:metadata", data).unwrap();
}

/// What Paper leaves of the `level.dat` in `folder`: without Hybrid's own part.
fn saved_by_paper(folder: &Path) {
    let path = folder.join("level.dat");
    let mut root = hybrid_storage::files::read_gzip_nbt(&path)
        .unwrap()
        .unwrap();
    let Some(Tag::Compound(data)) = root.get_mut("Data") else {
        unreachable!("level.dat has Data")
    };
    data.remove("hybrid");
    hybrid_storage::files::write_gzip_nbt(&path, &root, false).unwrap();
}

/// A server that ran before keeps the UUIDs its plugins know: noted beside Paper's, written for
/// Paper where it has none. An extra world Hybrid never ran takes Paper's.
#[test]
fn worlds_of_an_existing_server_keep_their_uuids() {
    let extra = "[extra-worlds.lobby]\ngenerator = \"void\"\n";
    let (dir, server) = start("uid-existing", extra);
    server.shutdown();
    fs::remove_file(dir.join(NOTE)).unwrap();
    for (name, paper) in [
        ("overworld", Some(1)),
        ("the_nether", None),
        ("lobby", Some(2)),
    ] {
        fs::remove_dir_all(metadata(&dir, name).join("data/paper")).unwrap();
        if let Some(uid) = paper {
            set_paper_uid(&dir, name, uid);
        }
    }
    set_paper_uid(&dir, "the_end", by_name("minecraft:the_end"));
    for _ in 0..2 {
        let server = start_in(&dir, extra);
        for name in ["overworld", "the_nether", "the_end", "lobby"] {
            let key = hybrid_data::registry::qualify(name).into_owned();
            assert_eq!(uid(&server, &key), by_name(&key), "{name}");
        }
        server.shutdown();
        assert_eq!(paper_uid(&dir, "overworld"), Some(1), "Paper's stays");
        assert_eq!(paper_uid(&dir, "lobby"), Some(2));
        assert_eq!(
            paper_uid(&dir, "the_nether"),
            Some(by_name("minecraft:the_nether"))
        );
    }
    // Another world under the name of a kept one has its own.
    set_paper_uid(&dir, "lobby", 3);
    // The owner chooses Paper's UUID.
    let note = fs::read_to_string(dir.join(NOTE)).unwrap();
    fs::write(
        dir.join(NOTE),
        note.replace("minecraft:overworld", "minecraft:removed"),
    )
    .unwrap();
    let server = start_in(&dir, extra);
    assert_eq!(uid(&server, "minecraft:overworld"), 1);
    assert_eq!(uid(&server, "minecraft:lobby"), 3);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A folder Paper ran last has Paper's UUIDs, also at the later starts; so has a world in its
/// own folder (`uid.dat`).
#[test]
fn a_paper_folder_brings_its_uuids() {
    let (dir, server) = start("uid-paper", "");
    server.shutdown();
    fs::remove_file(dir.join(NOTE)).unwrap();
    saved_by_paper(&dir.join("world"));
    set_paper_uid(&dir, "overworld", PAPER);
    let own = dir.join("Old");
    let key = "minecraft:overworld";
    crate::world_setup::WorldGen::create_single(&own, (key, key), None, 5, true).unwrap();
    hybrid_storage::level_dat::LevelData::new("Old")
        .write(&own)
        .unwrap();
    fs::write(own.join("uid.dat"), 7u128.to_be_bytes()).unwrap();
    for _ in 0..2 {
        let server = start_in(&dir, "[extra-worlds.Old]\n");
        assert_eq!(uid(&server, key), PAPER);
        assert_eq!(uid(&server, "minecraft:old"), 7);
        server.shutdown();
        assert_eq!(paper_uid(&dir, "overworld"), Some(PAPER));
    }
    let _ = fs::remove_dir_all(&dir);
}

/// New worlds get a UUID Paper finds; a copied folder loads once it has one of its own, also
/// when the copy left the file out (Multiverse's clone).
#[test]
fn new_and_copied_worlds_have_uuids_of_their_own() {
    let (dir, mut server) = start("uid-new", "[extra-worlds.lobby]\ngenerator = \"void\"\n");
    let lobby = uid(&server, "minecraft:lobby");
    assert_ne!(lobby, by_name("minecraft:lobby"));
    assert_eq!(paper_uid(&dir, "lobby"), Some(lobby));
    let copy = metadata(&dir, "copy");
    for file in [
        "level.dat",
        "data/minecraft/world_gen_settings.dat",
        "data/paper/metadata.dat",
    ] {
        fs::create_dir_all(copy.join(file).parent().unwrap()).unwrap();
        fs::copy(metadata(&dir, "lobby").join(file), copy.join(file)).unwrap();
    }
    let spec = |server: &Server| {
        let mut world = server.config.extra_worlds[0].clone();
        world.name = "copy".to_owned();
        crate::worlds::WorldSpec::from_config(&world).unwrap()
    };
    let refused = server.open_world(&spec(&server), false);
    assert!(refused.unwrap_err().to_string().contains("minecraft:lobby"));
    fs::remove_file(copy.join("data/paper/metadata.dat")).unwrap();
    server.open_world(&spec(&server), false).unwrap();
    let copied = uid(&server, "minecraft:copy");
    assert_ne!(copied, lobby);
    assert_eq!(paper_uid(&dir, "copy"), Some(copied));
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// Worlds keep their UUID when the storage layout changes, and those that moved out of their
/// Spigot folders leave none behind, unless something else is in it.
#[test]
fn a_changed_layout_keeps_uuids_and_leaves_no_folder() {
    let spigot = "storage.layout = \"spigot\"\n";
    let (dir, server) = start("uid-layout", spigot);
    let keys = ["minecraft:the_nether", "minecraft:the_end"];
    let uids = keys.map(|key| uid(&server, key));
    server.shutdown();
    assert!(dir.join("world_nether/uid.dat").is_file());
    fs::write(dir.join("world_the_end/notes.txt"), "mine").unwrap();
    let vanilla = "storage.layout = \"vanilla\"\n";
    // The second time Paper's file has the UUID already.
    for toml in [vanilla, spigot, vanilla] {
        let server = start_in(&dir, toml);
        assert_eq!(keys.map(|key| uid(&server, key)), uids, "{toml}");
        server.shutdown();
        assert_eq!(dir.join("world_nether").exists(), toml == spigot);
        assert!(dir.join("world_the_end/notes.txt").is_file());
    }
    let _ = fs::remove_dir_all(&dir);
}
