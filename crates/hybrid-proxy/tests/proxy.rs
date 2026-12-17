//! The proxy in front of two in-process Hybrid servers with modern forwarding: a player
//! joins the first server, switches to the second with `/server` without reconnecting, is moved
//! by the console's `send`, and is sent back to the first when the second stops. Both servers are Hybrid, so the proxy
//! relays them over the trusted pass-through link.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use hybrid_protocol::Packet;
use hybrid_protocol::client::{ClientError, TestClient};
use hybrid_protocol::commands::NodeKind;
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::play::clientbound::StartConfiguration;
use hybrid_protocol::packets::play::serverbound::{
    ChatCommand, ChunkBatchReceived, CommandSuggestion, ConfigurationAcknowledged, KeepAlive,
};
use hybrid_protocol::sets::ClientboundPlay;
use hybrid_proxy::{Proxy, ProxyConfig};
use hybrid_server::{ServerBuilder, VanillaPack};

const TIMEOUT: Duration = Duration::from_secs(20);
const SECRET: &str = "proxy-test-secret";

fn server_dir(name: &str, max_players: u32) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-proxy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("server.properties"),
        format!("view-distance=2\nonline-mode=false\nmax-players={max_players}\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join("hybrid.toml"),
        format!("profile = \"vanilla\"\n[proxy]\nvelocity-secret = \"{SECRET}\"\n"),
    )
    .unwrap();
    std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
    dir
}

/// Receives play packets until `f` matches, answering keepalives and chunk batches. A
/// `start_configuration` returns `None`.
fn until(
    client: &mut TestClient<TcpStream>,
    what: &str,
    mut f: impl FnMut(&ClientboundPlay) -> bool,
) -> Option<ClientboundPlay> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        let raw = client.recv_raw().expect("receive");
        if raw.first() == Some(&u8::try_from(StartConfiguration::ID).unwrap()) && raw.len() == 1 {
            return None;
        }
        let packet = ClientboundPlay::decode(&raw).expect("decode");
        match &packet {
            ClientboundPlay::KeepAlive(k) => client.send(&KeepAlive { id: k.id }).unwrap(),
            ClientboundPlay::ChunkBatchFinished(_) => client
                .send(&ChunkBatchReceived {
                    desired_chunks_per_tick: 64.0,
                })
                .unwrap(),
            ClientboundPlay::Disconnect(d) => panic!("kicked: {}", d.reason.plain()),
            _ => {}
        }
        if f(&packet) {
            return Some(packet);
        }
    }
}

/// Waits for the play login and returns its `max_players`, which tells the servers apart.
fn login_max_players(client: &mut TestClient<TcpStream>) -> i32 {
    match until(client, "login", |p| matches!(p, ClientboundPlay::Login(_))) {
        Some(ClientboundPlay::Login(l)) => l.max_players,
        _ => panic!("expected login"),
    }
}

/// Waits for `start_configuration`, acknowledges and runs the configuration phase.
fn reconfigure(client: &mut TestClient<TcpStream>, what: &str) {
    assert!(until(client, what, |_| false).is_none());
    client.send(&ConfigurationAcknowledged).unwrap();
    client.configure().expect("configuration after the switch");
}

#[test]
fn join_switch_and_fallback() {
    let mut servers = Vec::new();
    let mut addrs = Vec::new();
    for (name, max) in [("a", 11), ("b", 22)] {
        let mut builder = ServerBuilder::new(server_dir(name, max));
        builder.vanilla_pack(VanillaPack::None).network(false);
        let server = builder.start().expect("server starts");
        addrs.push(server.local_addr().expect("network"));
        let handle = server.handle();
        servers.push((handle, std::thread::spawn(move || server.run())));
    }

    let mut config = ProxyConfig::parse(&format!(
        "bind = \"127.0.0.1:0\"\nonline-mode = false\ntry = [\"a\", \"b\"]\n\
         [servers]\na = \"{}\"\nb = \"{}\"\n[limits]\nlogin-interval-ms = 0\n",
        addrs[0], addrs[1]
    ))
    .unwrap();
    config.secret = hybrid_net::velocity::Secret::new(SECRET.as_bytes());
    let proxy = Proxy::start(config).unwrap();

    // A direct connection to a backend is refused: forwarding is required.
    let stream = TcpStream::connect(addrs[1]).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut direct = TestClient::new(stream);
    direct.handshake("localhost", 25565, Intent::Login).unwrap();
    assert!(direct.login("Mallory", None).is_err());

    // Join through the proxy: the first server of the try order.
    let stream = TcpStream::connect(proxy.local_addr()).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut client = TestClient::new(stream);
    client
        .handshake("localhost", proxy.local_addr().port(), Intent::Login)
        .unwrap();
    let profile = client.login("Alice", None).unwrap();
    assert_eq!(profile.name, "Alice");
    client.configure().unwrap();
    assert_eq!(login_max_players(&mut client), 11);

    // The proxy's commands are in the command tree.
    let tree = until(&mut client, "commands", |p| {
        matches!(p, ClientboundPlay::Commands(_))
    });
    let Some(ClientboundPlay::Commands(tree)) = tree else {
        panic!("expected commands");
    };
    let root = &tree.0.nodes[usize::try_from(tree.0.root).unwrap()];
    assert!(root.children.iter().any(|&c| matches!(
        &tree.0.nodes[usize::try_from(c).unwrap()].kind,
        NodeKind::Literal(l) if l == "server"
    )));

    // `/server` completes server names.
    client
        .send(&CommandSuggestion {
            id: 7,
            command: "/server ".to_owned(),
        })
        .unwrap();
    let suggestions = until(&mut client, "suggestions", |p| {
        matches!(p, ClientboundPlay::CommandSuggestions(_))
    });
    let Some(ClientboundPlay::CommandSuggestions(s)) = suggestions else {
        panic!("expected suggestions");
    };
    let names: Vec<&str> = s.suggestions.iter().map(|s| s.text.as_str()).collect();
    assert_eq!((s.id, s.start, s.length, names), (7, 8, 0, vec!["a", "b"]));

    // Switch to the second server without reconnecting.
    client
        .send(&ChatCommand {
            command: "server b".to_owned(),
        })
        .unwrap();
    reconfigure(&mut client, "the switch to b");
    assert_eq!(login_max_players(&mut client), 22);
    assert!(proxy.console("glist").contains("[b] (1): Alice"));

    // The console moves players: one by name, then everybody.
    assert_eq!(proxy.console("send alice a"), "Sending 1 players to a.");
    reconfigure(&mut client, "the send to a");
    assert_eq!(login_max_players(&mut client), 11);
    assert_eq!(proxy.console("send all b"), "Sending 1 players to b.");
    reconfigure(&mut client, "the send to b");
    assert_eq!(login_max_players(&mut client), 22);

    // The second server stops: the proxy falls back to the first.
    let (handle, thread) = servers.pop().unwrap();
    handle.stop();
    thread.join().unwrap();
    reconfigure(&mut client, "the fallback to a");
    assert_eq!(login_max_players(&mut client), 11);

    proxy.shutdown();
    for (handle, thread) in servers {
        handle.stop();
        thread.join().unwrap();
    }
}

/// A player no server admits (whitelists on, #206) is disconnected with the last server's
/// reason after each server was tried once, instead of being passed between them.
#[test]
fn refused_everywhere_ends_with_the_reason() {
    let mut servers = Vec::new();
    let mut addrs = Vec::new();
    for name in ["wl-a", "wl-b"] {
        let dir = server_dir(name, 20);
        let properties = dir.join("server.properties");
        let mut text = std::fs::read_to_string(&properties).unwrap();
        text.push_str("white-list=true\n");
        std::fs::write(&properties, text).unwrap();
        let mut builder = ServerBuilder::new(dir);
        builder.vanilla_pack(VanillaPack::None).network(false);
        let server = builder.start().expect("server starts");
        addrs.push(server.local_addr().expect("network"));
        let handle = server.handle();
        servers.push((handle, std::thread::spawn(move || server.run())));
    }
    let mut config = ProxyConfig::parse(&format!(
        "bind = \"127.0.0.1:0\"\nonline-mode = false\ntry = [\"a\", \"b\"]\n\
         [servers]\na = \"{}\"\nb = \"{}\"\n[limits]\nlogin-interval-ms = 0\n",
        addrs[0], addrs[1]
    ))
    .unwrap();
    config.secret = hybrid_net::velocity::Secret::new(SECRET.as_bytes());
    let proxy = Proxy::start(config).unwrap();

    let stream = TcpStream::connect(proxy.local_addr()).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut client = TestClient::new(stream);
    client
        .handshake("localhost", proxy.local_addr().port(), Intent::Login)
        .unwrap();
    client.login("Mallory", None).unwrap();
    // Each Hybrid refuses in its login state: the proxy tries the other server once,
    // then disconnects the client (in configuration) with the last server's reason.
    match client.configure() {
        Err(ClientError::Disconnected(reason)) => {
            assert_eq!(reason, "multiplayer.disconnect.not_whitelisted");
        }
        other => panic!("expected the servers' refusal, got {other:?}"),
    }
    // Nothing after the kick: the connection is closed.
    assert!(client.recv_raw().is_err());

    drop(proxy);
    for (handle, thread) in servers {
        handle.stop();
        thread.join().unwrap();
    }
}

/// Reads play packets until the server disconnects the client; the reason.
fn kicked(client: &mut TestClient<TcpStream>) -> String {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        assert!(Instant::now() < deadline, "timed out waiting for the kick");
        let raw = client.recv_raw().expect("receive");
        match ClientboundPlay::decode(&raw) {
            Ok(ClientboundPlay::Disconnect(d)) => return d.reason.plain(),
            Ok(ClientboundPlay::KeepAlive(k)) => client.send(&KeepAlive { id: k.id }).unwrap(),
            _ => {}
        }
    }
}

/// Behind a load balancer (PROXY protocol header), with the backend's description in the
/// server list, a second login of a player replacing the first, and the shutdown message.
#[test]
fn haproxy_ping_passthrough_duplicate_login_and_shutdown() {
    use std::io::Write;

    let dir = server_dir("passthrough", 11);
    let properties = dir.join("server.properties");
    let mut text = std::fs::read_to_string(&properties).unwrap();
    text.push_str("motd=Backend motd\n");
    std::fs::write(&properties, text).unwrap();
    let mut builder = ServerBuilder::new(dir);
    builder.vanilla_pack(VanillaPack::None).network(false);
    let server = builder.start().expect("server starts");
    let addr = server.local_addr().expect("network");
    let handle = server.handle();
    let thread = std::thread::spawn(move || server.run());

    let mut config = ProxyConfig::parse(&format!(
        "bind = \"127.0.0.1:0\"\nonline-mode = false\nmotd = \"&aProxy\"\nmax-players = 77\n\
         haproxy-protocol = true\nping-passthrough = \"description\"\n\
         kick-existing-players = true\ntry = [\"a\"]\n\
         [servers]\na = \"{addr}\"\n[limits]\nlogin-interval-ms = 0\n"
    ))
    .unwrap();
    config.secret = hybrid_net::velocity::Secret::new(SECRET.as_bytes());
    let proxy = Proxy::start(config).unwrap();
    let port = proxy.local_addr().port();
    let connect = |header: bool| {
        let mut stream = TcpStream::connect(proxy.local_addr()).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        if header {
            stream
                .write_all(b"PROXY TCP4 203.0.113.9 127.0.0.1 4000 25577\r\n")
                .unwrap();
        }
        TestClient::new(stream)
    };

    // Without the header the connection is closed.
    let mut client = connect(false);
    client.handshake("localhost", port, Intent::Status).unwrap();
    assert!(client.status().is_err());

    // The server list shows the backend's description with the proxy's player count.
    let mut client = connect(true);
    client.handshake("localhost", port, Intent::Status).unwrap();
    let status: serde_json::Value = serde_json::from_str(&client.status().unwrap()).unwrap();
    assert!(
        status["description"].to_string().contains("Backend motd"),
        "{status}"
    );
    assert_eq!(status["players"]["max"], 77);

    let join = || {
        let mut client = connect(true);
        client.handshake("localhost", port, Intent::Login).unwrap();
        client.login("Alice", None).unwrap();
        client.configure().unwrap();
        assert_eq!(login_max_players(&mut client), 11);
        client
    };
    let mut first = join();
    // Logging in again disconnects the first connection.
    let mut second = join();
    assert_eq!(kicked(&mut first), "multiplayer.disconnect.duplicate_login");
    assert!(proxy.console("glist").contains("[a] (1): Alice"));

    proxy.shutdown();
    assert_eq!(kicked(&mut second), "The proxy is shutting down.");
    handle.stop();
    thread.join().unwrap();
}

/// Ping pass-through to a server that is down shows the proxy's own server list answer (#472).
#[test]
fn ping_passthrough_falls_back_when_the_server_is_down() {
    let unused = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let down = unused.local_addr().unwrap();
    drop(unused);
    let config = ProxyConfig::parse(&format!(
        "bind = \"127.0.0.1:0\"\nonline-mode = false\nmotd = \"Own motd\"\n\
         ping-passthrough = \"all\"\ntry = [\"a\"]\n[servers]\na = \"{down}\"\n"
    ))
    .unwrap();
    let proxy = Proxy::start(config).unwrap();
    let stream = TcpStream::connect(proxy.local_addr()).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut client = TestClient::new(stream);
    client
        .handshake("localhost", proxy.local_addr().port(), Intent::Status)
        .unwrap();
    let status: serde_json::Value = serde_json::from_str(&client.status().unwrap()).unwrap();
    assert_eq!(status["description"], "Own motd");
    proxy.shutdown();
}
