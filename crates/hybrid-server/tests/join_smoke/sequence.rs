//! Initial play state and packet order of the joining client.

use super::*;

fn check_join(player: &mut Player) {
    player.client.configure().unwrap();
    // Like Vanilla, no keepalive right after a protocol switch: the client answers it before
    // its outbound protocol is switched and disconnects (#135).
    assert!(
        !player.client.received.contains(&"keep_alive"),
        "keepalive during configuration"
    );
    // `login` comes first: the client has no level before it and fails on other play packets,
    // also on broadcasts that reach a player already listed (#199).
    let first = player.recv();
    assert!(
        matches!(first, ClientboundPlay::Login(_)),
        "first play packet is not login: {first:?}"
    );
    let packet_name = |packet: &ClientboundPlay| match packet {
        ClientboundPlay::Unhandled { id } => {
            let name =
                hybrid_protocol::ids::play::clientbound::NAMES[usize::try_from(*id).unwrap()];
            name.strip_prefix("minecraft:").unwrap_or(name)
        }
        _ => packet.name(),
    };
    let mut order = Vec::new();
    let teleport = player.until("player_position", |p| {
        order.push(packet_name(p));
        match p {
            ClientboundPlay::PlayerPosition(t) => Some(t.clone()),
            _ => None,
        }
    });
    let pos = teleport.change.position;
    player.send(&AcceptTeleportation {
        id: teleport.teleport_id,
        x: pos.x,
        y: pos.y,
        z: pos.z,
        y_rot: teleport.change.y_rot,
        x_rot: teleport.change.x_rot,
    });
    let mut content = None;
    player.commands = player.until("commands", |p| {
        order.push(packet_name(p));
        match p {
            ClientboundPlay::ContainerSetContent(c) => {
                content = Some((c.state_id, c.items[0].clone()));
                None
            }
            ClientboundPlay::ContainerSetSlot(slot) => {
                let (state, result) = content.take().expect("full menu before result");
                assert_eq!(
                    (slot.container_id, slot.slot, slot.state_id),
                    (0, 0, state + 1)
                );
                assert_eq!(slot.item, result);
                None
            }
            ClientboundPlay::Commands(tree) => {
                let nodes = &tree.0.nodes;
                let root = usize::try_from(tree.0.root).ok().and_then(|i| nodes.get(i));
                Some(
                    root.map(|r| {
                        r.children
                            .iter()
                            .filter_map(|&c| match nodes.get(usize::try_from(c).ok()?)?.kind {
                                NodeKind::Literal(ref name) => Some(name.clone()),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                )
            }
            ClientboundPlay::LevelChunkWithLight(_) => panic!("chunk before command tree"),
            _ => None,
        }
    });
    // Stable landmarks of Purpur #2670, excluding weather and other players' broadcasts.
    let expected = [
        "change_difficulty",
        "player_abilities",
        "set_held_slot",
        "update_recipes",
        "entity_event",
        "recipe_book_settings",
        "recipe_book_add",
        "player_position",
        "server_data",
        "initialize_border",
        "set_time",
        "set_default_spawn_position",
        "ticking_state",
        "ticking_step",
        "container_set_content",
        "container_set_slot",
        "player_info_update",
        "set_chunk_cache_radius",
        "set_simulation_distance",
        "set_chunk_cache_center",
        "initialize_border",
        "set_time",
        "set_default_spawn_position",
        "ticking_state",
        "ticking_step",
        "post_effects",
        "container_set_content",
        "container_set_slot",
        "commands",
    ];
    order.retain(|packet| expected.contains(packet));
    assert_eq!(order, expected);
    player.until("chunks", |p| {
        matches!(p, ClientboundPlay::LevelChunkWithLight(_)).then_some(())
    });
    player.send(&PlayerLoaded);
}

#[test]
fn purpur_login_packet_order() {
    let dir = std::env::temp_dir().join(format!("hybrid-purpur-join-{}", std::process::id()));
    write_world(&dir).unwrap();
    std::fs::write(dir.join("hybrid.toml"), "profile = \"balanced\"\n").unwrap();
    let mut builder = ServerBuilder::new(&dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let opener = server.virtual_opener().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());
    let mut player = connect(&opener, "Alice");
    check_join(&mut player);
    handle.stop();
    thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
