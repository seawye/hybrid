//! What the fuzz targets share.

use std::sync::{LazyLock, Once};

use hybrid_multiversion::{Accepted, Adapter, State};
use hybrid_protocol::item::{RegistryInfo, install_registries};

/// The registries a running server installs: without them item stacks and texts are checked less.
pub fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut info = RegistryInfo::default();
        for (registry, names) in [
            (
                "minecraft:enchantment",
                ["minecraft:sharpness", "minecraft:mending"].as_slice(),
            ),
            ("minecraft:dialog", ["minecraft:server_links"].as_slice()),
        ] {
            let names: Vec<_> = names.iter().map(|&name| name.to_owned()).collect();
            info.sizes.insert(registry.to_owned(), names.len());
            info.names.insert(registry.to_owned(), names);
        }
        info.selector = Some(|pattern| pattern.starts_with('@'));
        install_registries(info);
    });
}

/// The input of the multi-version targets: the adapter of a supported older version (first byte)
/// in a state (second byte) and the packets, each after its length as two bytes (big endian; the
/// last one may be cut short). The translation keeps state between them.
pub fn adapter(data: &[u8]) -> Option<(Adapter, State, impl Iterator<Item = &[u8]>)> {
    static ACCEPTED: LazyLock<Accepted> = LazyLock::new(Accepted::all);
    install();
    let [version, state, rest @ ..] = data else {
        return None;
    };
    let mut rest = rest;
    let versions = ACCEPTED.versions();
    let version = versions[usize::from(*version) % versions.len()];
    let state = [State::Login, State::Configuration, State::Play][usize::from(*state) % 3];
    let packets = std::iter::from_fn(move || {
        let [a, b, tail @ ..] = rest else {
            return None;
        };
        let len = usize::from(u16::from_be_bytes([*a, *b])).min(tail.len());
        let (packet, next) = tail.split_at(len);
        rest = next;
        Some(packet)
    });
    Some((ACCEPTED.adapter(version.protocol, state)?, state, packets))
}
