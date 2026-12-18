//! Built-in proximity voice chat loader (`voice-chat=true` in `server.properties`).
//!
//! Statically links `hybrid-voice` into the server binary so voice chat works on every target
//! (including static musl builds) with zero JVM overhead, while automatically yielding when a
//! Java voice plugin (Simple Voice Chat or Plasmo Voice) is present in `plugins/`.

use std::path::Path;

use hybrid_config::Config;
use hybrid_plugin_host::PluginHost;

/// Loads the built-in Rust proximity voice chat when `voice-chat=true` in `server.properties`,
/// automatically yielding if an external Java voice plugin is installed in `plugins/`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn maybe_load(host: &PluginHost, plugins_dir: &Path, config: &Config) {
    if !config.properties.voice_chat || !config.server.plugins.enabled {
        return;
    }
    if let Some(conflict) = external_voice_plugin(plugins_dir) {
        log::info!(
            "Built-in voice chat (voice-chat=true) yielded to external voice plugin {conflict}"
        );
        return;
    }
    let manifest = hybrid_plugin_host::Manifest {
        id: "hybrid-voice".to_owned(),
        name: "Hybrid Voice".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        api: (1, 0),
        library: "hybrid_voice".to_owned(),
        depends: Vec::new(),
        soft_depends: Vec::new(),
        threading: hybrid_plugin_host::Threading::Concurrent,
        uses: vec!["network".to_owned()],
        provides: Vec::new(),
        description: "Built-in proximity voice chat (Simple Voice Chat 2.6 protocol).".to_owned(),
        authors: vec!["Hybrid Contributors".to_owned()],
        website: String::new(),
        sleep_safe: true,
    };
    if let Err(e) = host.load_builtin(&manifest, hybrid_voice::hybrid_plugin_abi) {
        log::error!("Could not load built-in voice chat: {e}");
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn maybe_load(_host: &PluginHost, _plugins_dir: &Path, _config: &Config) {}

/// Returns the filename of a conflicting Java voice chat plugin jar in `plugins_dir`, if any.
#[cfg(not(target_arch = "wasm32"))]
fn external_voice_plugin(plugins_dir: &Path) -> Option<String> {
    let entries = hybrid_platform::fs::read_dir(plugins_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".jar") {
            continue;
        }
        if lower.contains("voicechat") || lower.contains("plasmo") {
            return Some(name);
        }
    }
    None
}
