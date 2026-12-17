//! Which loaded plugins keep an empty server from sleeping (`performance.sleep`): only the
//! ones that do not declare `sleep-safe`, unless `with-plugins` is set.

use super::blocker;

fn load_config(hybrid_toml: &str) -> hybrid_config::Config {
    let dir = std::env::temp_dir().join(format!(
        "hybrid-sleep-{}-{}",
        std::process::id(),
        hybrid_toml.len()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("server.properties"),
        "pause-when-empty-seconds=60\n",
    )
    .unwrap();
    std::fs::write(dir.join(hybrid_config::HYBRID_FILE), hybrid_toml).unwrap();
    let config = hybrid_config::Config::load(&dir).expect("the configuration loads");
    let _ = std::fs::remove_dir_all(&dir);
    config
}

#[test]
#[cfg(unix)]
fn sleep_safe_plugins_let_the_server_sleep_others_keep_it_awake() {
    let config = load_config("");
    // Only sleep-safe plugins loaded (trim, voice, tab list, distant): none keeps it awake.
    assert_eq!(blocker(&config, &[]), None);
    // A plugin that does not declare it keeps the server awake, as before.
    let why = blocker(&config, &["other".to_owned()]).expect("it stays awake");
    assert!(why.contains("(other)"), "{why}");
    // `with-plugins` lets it sleep with every plugin.
    let config = load_config("[performance.sleep]\nwith-plugins = true\n");
    assert_eq!(blocker(&config, &["other".to_owned()]), None);
}
