//! The `hello` example's `lang/` files through a host: the server renders its key into the
//! system messages of players of different locales, and leaves Vanilla keys alone.

use std::sync::Arc;

use hybrid_abi::events::event;
use hybrid_abi::network as net;
use hybrid_abi::status;
use hybrid_nbt::{Budget, Compound, List, Tag};
use hybrid_plugin_host::{
    Around, GameEvent, NoWorlds, PacketInterest, PacketProtocol, Peer, PluginHost, Protocol,
    Settings, Verdict, loader,
};

/// A protocol with one play packet, `system_chat`: a text component and an overlay byte.
struct ChatProtocol;

impl PacketProtocol for ChatProtocol {
    fn version(&self) -> i32 {
        0
    }

    fn names(&self, _state: u32, _direction: u32) -> &'static [&'static str] {
        &["minecraft:system_chat"]
    }

    fn interest(&self, _wanted: &[PacketInterest]) {}

    fn decode_value(
        &self,
        _state: u32,
        _direction: u32,
        body: &[u8],
    ) -> Result<Compound, (i32, String)> {
        let mut rest = body
            .get(1..)
            .ok_or((status::INVALID_ARGUMENT, String::new()))?;
        let content = hybrid_nbt::read::read_network(&mut rest, &mut Budget::new(1 << 20, 512))
            .ok()
            .flatten()
            .ok_or((status::INVALID_ARGUMENT, "no text".to_owned()))?;
        let overlay = rest.first().copied().unwrap_or(0);
        Ok(Compound::new()
            .with("content", content)
            .with("overlay", Tag::Byte(i8::try_from(overlay).unwrap_or(0))))
    }

    fn encode_value(
        &self,
        _state: u32,
        _direction: u32,
        id: i32,
        value: &Compound,
    ) -> Result<Vec<u8>, (i32, String)> {
        let content = value
            .get("content")
            .ok_or((status::INVALID_ARGUMENT, String::new()))?;
        Ok(chat_body(id, content))
    }
}

fn chat_body(id: i32, content: &Tag) -> Vec<u8> {
    let mut body = vec![u8::try_from(id).unwrap()];
    hybrid_nbt::write::write_network(content, &mut body).unwrap();
    body.push(0);
    body
}

fn translatable(key: &str, args: &[&str]) -> Tag {
    let with = args.iter().map(|a| Tag::String((*a).to_owned())).collect();
    Tag::Compound(
        Compound::new()
            .with("translate", key.to_owned())
            .with("with", Tag::List(List(with)))
            .with("color", "green".to_owned()),
    )
}

/// The text a client shows for a component (texts only).
fn shown(tag: &Tag, out: &mut String) {
    match tag {
        Tag::String(s) => out.push_str(s),
        Tag::Compound(c) => {
            if let Some(Tag::String(s)) = c.get("text") {
                out.push_str(s);
            }
            if let Some(Tag::String(key)) = c.get("translate") {
                out.push_str(key);
            }
            if let Some(Tag::List(l)) = c.get("extra") {
                l.0.iter().for_each(|t| shown(t, out));
            }
        }
        _ => {}
    }
}

#[test]
fn hello_example_answers_in_each_players_language() {
    super::build(&["hybrid-example-hello".to_owned()]);
    let dir =
        std::env::temp_dir().join(format!("hybrid-plugin-translations-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let plugins = dir.join("plugins");
    let folder = super::root().join("examples/hello");
    let library = super::built().join(loader::library_file(&super::library_name(&folder)));
    let id = super::install(&plugins, &folder, &library);
    let host = PluginHost::load(
        &plugins,
        Settings {
            enabled: true,
            skip_crashed: false,
            required: Vec::new(),
            data_version: 1,
            packet_protocol: Some(Protocol(Arc::new(ChatProtocol))),
            ..Settings::default()
        },
    );
    assert_eq!(host.plugins(), [id]);
    host.enable_all(&mut NoWorlds);
    let players = [(1u128, "ru_ru"), (2, "en_us"), (3, "de_at")];
    for (player, locale) in players {
        assert!(host.wants(event::PLAYER_CLIENT_OPTIONS));
        host.game_event(
            None,
            &mut GameEvent {
                kind: event::PLAYER_CLIENT_OPTIONS,
                entity: player,
                key: locale,
                ..GameEvent::default()
            },
        );
    }
    let send = |player: u128, body: &[u8]| {
        let peer = Peer {
            connection: u64::try_from(player).unwrap(),
            player,
            address: None,
        };
        host.packet_clientbound(
            peer,
            net::packet_state::PLAY,
            0,
            body,
            &mut Around::default(),
        )
    };

    let body = chat_body(0, &translatable("hello.reply", &["Steve"]));
    let expected = ["Привет, Steve!", "Hello, Steve!", "Hallo, Steve!"];
    for ((player, locale), expected) in players.into_iter().zip(expected) {
        let Verdict::Replace(out) = send(player, &body) else {
            panic!("{locale}: the text stays untranslated");
        };
        let value = ChatProtocol
            .decode_value(
                net::packet_state::PLAY,
                net::packet_direction::CLIENTBOUND,
                &out,
            )
            .unwrap();
        let content = value.get("content").unwrap();
        let mut text = String::new();
        shown(content, &mut text);
        assert_eq!(text, expected, "{locale}");
        let Tag::Compound(c) = content else {
            panic!("a compound");
        };
        assert_eq!(
            c.get("color"),
            Some(&Tag::String("green".to_owned())),
            "the style stays"
        );
    }

    // Vanilla keys and unknown keys reach every client byte for byte.
    for key in ["multiplayer.player.joined", "other.plugin.key"] {
        let body = chat_body(0, &translatable(key, &["Steve"]));
        assert_eq!(send(1, &body), Verdict::Pass, "{key}");
    }
    host.disable_all(&mut NoWorlds);
    let _ = std::fs::remove_dir_all(&dir);
}
