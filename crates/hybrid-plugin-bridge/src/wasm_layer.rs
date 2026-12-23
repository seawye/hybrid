//! One-step setup of WebAssembly plugins (`plugins.wasm.auto-setup`): when `plugins/wasm/` holds
//! `.wasm` plugins, the WebAssembly plugin layer (a native plugin that runs them with wasmtime)
//! is installed into `plugins/wasm/` before the plugins load, keeping the plugins and the
//! operator's files there. The layer release is pinned with its SHA-256 per target
//! (`wasm.txt`); an installed layer older than that is replaced by it
//! (`plugins.wasm.auto-update`). The server itself never links wasmtime. Without `.wasm`
//! plugins nothing happens.

use std::path::Path;

use crate::layer_setup::Layer;
use hybrid_config::WasmRules;
use hybrid_plugin_host::loader;

/// The layer, its pin and where it is released.
const LAYER: Layer = Layer {
    id: "wasm",
    name: "WebAssembly plugin layer",
    pins: include_str!("../wasm.txt"),
    releases: "https://github.com/seawye/hybrid-wasm/releases",
    settings: "plugins.wasm",
    build: "https://github.com/seawye/hybrid-wasm, scripts/package.sh",
    kept: "its plugins, permissions.toml and the plugins' folders",
    own: &[],
};

/// Installs or updates the layer the WebAssembly plugins in `plugins/wasm/` need, as far as
/// `rules` allow. Failures are logged; the server starts anyway, without those plugins.
pub fn prepare(plugins: &Path, rules: &WasmRules) {
    let wasm = loader::wasm_plugins(plugins);
    if wasm.is_empty() {
        return;
    }
    LAYER.recover(plugins);
    let installed = LAYER.dir(plugins).join("plugin.toml").is_file();
    if let Some((old, archive)) = installed.then(|| LAYER.outdated(plugins)).flatten() {
        LAYER.update(
            plugins,
            (rules.auto_setup, rules.auto_update),
            &old,
            &archive,
        );
    } else if !installed {
        log::info!(
            "Found {} WebAssembly plugin(s) in {}. They run on the WebAssembly plugin layer.",
            wasm.len(),
            LAYER.dir(plugins).display()
        );
        LAYER.install(plugins, rules.auto_setup, LAYER.pinned(loader::TARGET));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_parse() {
        let target = loader::TARGET;
        if let Some(archive) = LAYER.pinned(target) {
            assert_eq!(archive.sha256.len(), 64);
            assert!(archive.url.ends_with(&archive.file));
        }
        let pins = format!(
            "# comment\nversion 0.2.0\n{}  wasm-0.2.0-{target}.tar.gz\n",
            "A".repeat(64)
        );
        let layer = Layer {
            pins: Box::leak(pins.into_boxed_str()),
            ..LAYER
        };
        let archive = layer.pinned(target);
        assert!(archive.as_ref().is_some_and(|a| a.url
            == format!(
                "https://github.com/seawye/hybrid-wasm/releases/download/v0.2.0/wasm-0.2.0-{target}.tar.gz"
            )
            && a.sha256 == "a".repeat(64)));
        assert!(layer.pinned("no-such-target").is_none());
    }
}
