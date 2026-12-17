use super::*;

fn server_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hybrid-old-plugin-folders-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("world")).unwrap();
    dir
}

/// The world settings of a world with the one dimension `key`.
fn settings(dir: &Path, key: &str) {
    let stem = Compound::new().with("type", "minecraft:overworld");
    let data = Compound::new()
        .with("seed", 42_i64)
        .with("dimensions", Compound::new().with(key, stem));
    hybrid_storage::write_saved_data(dir, WORLD_GEN_SETTINGS, data).unwrap();
}

/// The folder an older Hybrid saved the plugin world `iris:name` in.
fn old_world(server: &Path) -> PathBuf {
    let old = server.join("iris_name");
    settings(&old, "minecraft:iris_name");
    let generators = Compound::new().with(
        "minecraft:iris_name",
        Compound::new()
            .with("generator", "Iris:overworld")
            .with("engine", "classic"),
    );
    let data = Compound::new().with("hybrid", Compound::new().with("generators", generators));
    files::write_gzip_nbt(
        &old.join("level.dat"),
        &Compound::new().with("Data", data),
        false,
    )
    .unwrap();
    let chunks = old.join("dimensions/minecraft/iris_name");
    fs::create_dir_all(chunks.join("region")).unwrap();
    fs::write(chunks.join("region/r.0.0.mca"), b"chunks").unwrap();
    fs::create_dir_all(chunks.join("data/minecraft")).unwrap();
    fs::write(chunks.join("data/minecraft/raids.dat"), b"raids").unwrap();
    fs::create_dir_all(old.join("iris")).unwrap();
    fs::write(old.join("iris/pack.json"), b"{}").unwrap();
    old
}

fn adopt(server: &Path) -> Result<(), String> {
    adopt_old_plugin_world(server, &server.join("world"), "iris:name")
}

fn nbt_has(file: &Path, at: &[&str], key: &str) -> bool {
    let mut compound = files::read_gzip_nbt(file).unwrap().unwrap();
    for name in at {
        compound = compound.get(name).unwrap().as_compound().unwrap().clone();
    }
    compound.get(key).is_some()
}

#[test]
fn moves_an_old_plugin_world_into_its_dimension_folder_once() {
    let server = server_dir("move");
    let old = old_world(&server);
    adopt(&server).unwrap();

    let new = server.join("world/dimensions/iris/name");
    assert!(!old.exists() && !server.join("iris_name.adopted").exists());
    assert!(!server.join("world/dimensions/iris/.name.adopting").exists());
    assert_eq!(fs::read(new.join("region/r.0.0.mca")).unwrap(), b"chunks");
    assert_eq!(
        fs::read(new.join("data/minecraft/raids.dat")).unwrap(),
        b"raids"
    );
    assert_eq!(fs::read(new.join("iris/pack.json")).unwrap(), b"{}");
    let settings = hybrid_storage::saved_data_path(&new, WORLD_GEN_SETTINGS);
    assert!(nbt_has(&settings, &["data", "dimensions"], "iris:name"));
    assert!(!nbt_has(
        &settings,
        &["data", "dimensions"],
        "minecraft:iris_name"
    ));
    let level = new.join("level.dat");
    assert!(nbt_has(
        &level,
        &["Data", "hybrid", "generators"],
        "iris:name"
    ));
    assert!(!new.join("dimensions").exists());

    // Idempotent: a second start changes nothing.
    let before = fs::read(&settings).unwrap();
    adopt(&server).unwrap();
    assert_eq!(fs::read(&settings).unwrap(), before);
    assert!(!old.exists());
    let _ = fs::remove_dir_all(&server);
}

#[test]
fn never_overwrites_a_dimension_folder_with_data() {
    let server = server_dir("both");
    let old = old_world(&server);
    let new = server.join("world/dimensions/iris/name");
    settings(&new, "iris:name");
    let theirs = hybrid_storage::saved_data_path(&new, WORLD_GEN_SETTINGS);
    let before = fs::read(&theirs).unwrap();
    for _ in 0..2 {
        adopt(&server).unwrap();
        assert_eq!(fs::read(&theirs).unwrap(), before);
        assert_eq!(
            fs::read(old.join("dimensions/minecraft/iris_name/region/r.0.0.mca")).unwrap(),
            b"chunks"
        );
        assert!(!new.join("region").exists());
    }
    let _ = fs::remove_dir_all(&server);
}

#[test]
fn leaves_other_folders_and_finishes_a_stopped_move() {
    let server = server_dir("other");
    // An extra world of another key in a folder of that name stays.
    let other = server.join("iris_name");
    settings(&other, "minecraft:overworld");
    adopt(&server).unwrap();
    assert!(other.join("data").exists());
    assert!(!server.join("world/dimensions/iris/name").exists());
    fs::remove_dir_all(&other).unwrap();

    // A file in both the world folder and its dimension folder: nothing moves.
    let old = old_world(&server);
    fs::write(old.join("data/minecraft/raids.dat"), b"other raids").unwrap();
    assert!(adopt(&server).is_err());
    assert!(
        old.join("dimensions/minecraft/iris_name/region/r.0.0.mca")
            .exists()
    );
    assert!(!server.join("world/dimensions/iris/.name.adopting").exists());
    assert!(!server.join("world/dimensions/iris/name").exists());
    fs::remove_file(old.join("data/minecraft/raids.dat")).unwrap();

    // Stopped between the renames: the next start finishes it.
    let places = Places::of(&server, &server.join("world"), "iris:name").unwrap();
    places.build().unwrap();
    fs::rename(&old, &places.moved).unwrap();
    adopt(&server).unwrap();
    let new = server.join("world/dimensions/iris/name");
    assert_eq!(fs::read(new.join("region/r.0.0.mca")).unwrap(), b"chunks");
    assert!(!places.moved.exists() && !places.building.exists() && !old.exists());
    let _ = fs::remove_dir_all(&server);
}
