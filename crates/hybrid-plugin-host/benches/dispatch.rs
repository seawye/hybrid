//! Plugin event dispatch through the C ABI into the bench plugin (`tests/plugins/bench`): a
//! block break whose handler does nothing (one dispatch), a block place whose handler makes one
//! upcall (a permission check), and 100 block breaks in a row. Plugin translations: a system
//! message with a Vanilla key (the byte scan only) and one with a key of the plugin's `lang/`
//! (decoded, rendered, encoded again) on their way to a player.
//!
//! The plugin library is `$HYBRID_BENCH_PLUGIN` (`cargo xtask microbench` builds it next to
//! the bench); without it the bench builds it with cargo (release-fast when measuring).

use std::path::{Path, PathBuf};
use std::process::Command;

use hybrid_abi::network as net;
use hybrid_nbt::{Budget, Compound, List, Tag};
use hybrid_plugin_host::{
    Around, GameEvent, NoWorlds, PacketInterest, PacketProtocol, Peer, PlaceFacts, PluginHost,
    Protocol, Settings, loader,
};
use microbench::{Bench, bench_group, bench_main, black_box};

const LIBRARY: &str = "hybrid_bench_plugin";

/// The built plugin library.
fn library() -> PathBuf {
    if let Some(path) = std::env::var_os("HYBRID_BENCH_PLUGIN") {
        return PathBuf::from(path);
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target"), PathBuf::from)
        .join("plugin-tests");
    let measure = std::env::args().any(|a| a == "--bench");
    let profile = if measure { "release-fast" } else { "debug" };
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(&root)
        .args(["build", "-q", "-p", "hybrid-bench-plugin", "--target-dir"])
        .arg(&target)
        .args(if measure {
            &["--profile", "release-fast"][..]
        } else {
            &[]
        })
        .status()
        .unwrap();
    assert!(status.success(), "building the bench plugin failed");
    target.join(profile).join(loader::library_file(LIBRARY))
}

/// A host with the bench plugin loaded and enabled; the folder is removed on drop.
struct Loaded {
    host: PluginHost,
    dir: PathBuf,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn load() -> Loaded {
    load_with("plugins", None)
}

/// [`load`] into folder `name`, with a packet protocol and the plugin's `lang/en_us.json`.
fn load_with(name: &str, texts: Option<(Protocol, &str)>) -> Loaded {
    let dir = std::env::temp_dir().join(format!("hybrid-bench-{name}-{}", std::process::id()));
    let package = dir.join("bench");
    std::fs::create_dir_all(&package).unwrap();
    // Embedded: the binary may run on another machine than the one it was built on.
    std::fs::write(
        package.join("plugin.toml"),
        include_str!("../tests/plugins/bench/plugin.toml"),
    )
    .unwrap();
    let library = library();
    std::fs::copy(&library, package.join(library.file_name().unwrap())).unwrap();
    let packet_protocol = texts.map(|(protocol, lang)| {
        std::fs::create_dir_all(package.join("lang")).unwrap();
        std::fs::write(package.join("lang/en_us.json"), lang).unwrap();
        protocol
    });
    let host = PluginHost::load(
        &dir,
        Settings {
            enabled: true,
            data_version: 1,
            packet_protocol,
            ..Settings::default()
        },
    );
    assert_eq!(host.plugins(), ["bench"], "the bench plugin loads");
    host.enable_all(&mut NoWorlds);
    Loaded { host, dir }
}

fn dispatch(c: &mut Bench) {
    let mut group = c.benchmark_group("plugin/dispatch");
    let loaded = load();
    let host = &loaded.host;
    let player = 0x1234_5678_9abc_def0_1234_5678_9abc_def0_u128;
    group.bench_function("block_break_noop", |b| {
        b.iter(|| {
            host.block_change(
                None,
                None,
                0,
                player,
                black_box([1, 64, 2]),
                "minecraft:stone",
            )
        });
    });
    let facts = PlaceFacts {
        against: [1, 63, 2],
        hand: 0,
        item: "{id:\"minecraft:stone\",count:1}",
    };
    group.bench_function("block_place_one_upcall", |b| {
        b.iter(|| {
            host.block_change(
                None,
                Some(&facts),
                0,
                player,
                black_box([1, 64, 2]),
                "minecraft:stone",
            )
        });
    });
    group.bench_function("block_break_noop_x100", |b| {
        b.iter(|| {
            let mut kept = 0;
            for x in 0..100 {
                kept += usize::from(host.block_change(
                    None,
                    None,
                    0,
                    player,
                    black_box([x, 64, 2]),
                    "minecraft:stone",
                ));
            }
            kept
        });
    });
    group.finish();
}

/// A protocol with one play packet, `system_chat`: an id byte and a network NBT text.
struct ChatProtocol;

impl PacketProtocol for ChatProtocol {
    fn version(&self) -> i32 {
        0
    }

    fn names(&self, _state: u32, _direction: u32) -> &'static [&'static str] {
        &["minecraft:system_chat"]
    }

    fn interest(&self, _wanted: &[PacketInterest]) {}

    fn decode_value(&self, _: u32, _: u32, body: &[u8]) -> Result<Compound, (i32, String)> {
        let mut rest = body.get(1..).unwrap_or_default();
        hybrid_nbt::read::read_network(&mut rest, &mut Budget::new(1 << 20, 512))
            .ok()
            .flatten()
            .map(|content| Compound::new().with("content", content))
            .ok_or((1, String::new()))
    }

    fn encode_value(
        &self,
        _: u32,
        _: u32,
        id: i32,
        value: &Compound,
    ) -> Result<Vec<u8>, (i32, String)> {
        Ok(chat(id, value.get("content").ok_or((1, String::new()))?))
    }
}

fn chat(id: i32, content: &Tag) -> Vec<u8> {
    let mut body = vec![u8::try_from(id).unwrap()];
    hybrid_nbt::write::write_network(content, &mut body).unwrap();
    body
}

fn chat_of(key: &str) -> Vec<u8> {
    let text = Compound::new()
        .with("translate", key.to_owned())
        .with(
            "with",
            Tag::List(List(vec![Tag::String("Steve".to_owned())])),
        )
        .with("color", "gold".to_owned());
    chat(0, &Tag::Compound(text))
}

fn translations(c: &mut Bench) {
    let mut group = c.benchmark_group("plugin/translations");
    let protocol = Protocol(std::sync::Arc::new(ChatProtocol));
    let loaded = load_with(
        "translations",
        Some((protocol, r#"{"bench.joined": "%s joined"}"#)),
    );
    let host = &loaded.host;
    let player = 7;
    host.game_event(
        None,
        &mut GameEvent {
            kind: hybrid_abi::events::event::PLAYER_CLIENT_OPTIONS,
            entity: player,
            key: "en_us",
            ..GameEvent::default()
        },
    );
    let peer = Peer {
        connection: 1,
        player,
        address: None,
    };
    let send = |body: &[u8]| {
        host.packet_clientbound(
            peer,
            net::packet_state::PLAY,
            0,
            body,
            &mut Around::default(),
        )
    };
    let vanilla = chat_of("multiplayer.player.joined");
    group.bench_function("system_chat_vanilla_key", |b| {
        b.iter(|| send(black_box(&vanilla)));
    });
    let plugin = chat_of("bench.joined");
    group.bench_function("system_chat_plugin_key", |b| {
        b.iter(|| send(black_box(&plugin)));
    });
    group.finish();
}

bench_group!(benches, dispatch, translations);
bench_main!(benches);
