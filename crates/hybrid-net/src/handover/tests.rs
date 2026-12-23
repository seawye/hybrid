#![cfg(target_os = "linux")]

use super::*;
use hybrid_protocol::cipher::Cfb8;
use hybrid_protocol::frame::FrameDecoder;
use hybrid_protocol::sets::ClientboundPlay;
use hybrid_protocol::types::Uuid;
use std::io::Read;
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::os::fd::{AsRawFd, OwnedFd};

/// A connected pair: (the server's side, the client's side).
fn pair() -> (TcpListener, TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let client = TcpStream::connect(listener.local_addr().expect("addr")).expect("connect");
    let (server, _) = listener.accept().expect("accept");
    (listener, server, client)
}

/// The longest host a client may send, with the query clients since 26.4 append.
fn long_host() -> String {
    format!("{:a<1024}:25565", "mc.example.org.?_o=")
}

fn handed(stream: TcpStream, write_cipher: Option<[u8; 32]>, threshold: i32) -> Handed {
    Handed {
        stream,
        profile: GameProfile {
            id: Uuid(0x1234_5678_9abc_def0),
            name: "Alex".to_owned(),
            properties: Vec::new(),
        },
        address: "203.0.113.7:51234".parse().expect("address"),
        protocol: hybrid_protocol::PROTOCOL_VERSION,
        info: ClientInfo::default(),
        brand: Some("vanilla".to_owned()),
        standing: Some(Standing::from_bits(1)),
        client_version: Some(776),
        threshold,
        read_cipher: Some([7; 32]),
        write_cipher,
        pending: vec![1, 2, 3],
        virtual_host: Some(long_host()),
    }
}

/// The first packet the client reads from `stream` through its cipher and threshold.
fn read_packet(client: &mut TcpStream, cipher: Option<&[u8; 32]>, threshold: i32) -> Vec<u8> {
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let mut bytes = Vec::new();
    client.read_to_end(&mut bytes).expect("read");
    // The client decrypts with the same CFB8 state the server encrypted with.
    let mut decoder = FrameDecoder::resume(None, threshold, &[]);
    if let Some(state) = cipher {
        let mut c = Cfb8::resume(state);
        c.decrypt(&mut bytes);
    }
    decoder.push(&bytes);
    decoder
        .next_frame()
        .expect("frame")
        .expect("a whole frame")
        .to_vec()
}

#[test]
fn package_survives_encoding() {
    let (listener, server, _client) = pair();
    let udp = UdpSocket::bind("127.0.0.1:0").expect("udp");
    let mut package = Package {
        listener: Some(listener),
        connections: vec![handed(server, Some([9; 32]), 256)],
        bedrock: Some(BedrockSockets {
            udp,
            signaling: None,
        }),
        started: 1_700_000_000_123,
        lost: Vec::new(),
    };
    let data = package.encode();
    // The decoded package owns the descriptors now: it takes them from `owned` by number.
    let mut owned: Vec<OwnedFd> = Vec::new();
    owned.extend(package.listener.take().map(OwnedFd::from));
    owned.extend(
        std::mem::take(&mut package.connections)
            .into_iter()
            .map(|c| OwnedFd::from(c.stream)),
    );
    owned.extend(package.bedrock.take().map(|b| OwnedFd::from(b.udp)));
    drop(package);
    let raw: Vec<i32> = owned.iter().map(AsRawFd::as_raw_fd).collect();
    let [listener_fd, stream_fd, udp_fd] = <[i32; 3]>::try_from(raw).expect("three descriptors");
    let (listener_fd, streams, udp_fd) = (Some(listener_fd), vec![stream_fd], Some(udp_fd));

    let mut decoded = Package::decode(&data, |fd| {
        let at = owned.iter().position(|o| o.as_raw_fd() == fd)?;
        Some(owned.swap_remove(at))
    })
    .expect("decode");
    assert_eq!(decoded.started, 1_700_000_000_123);
    assert_eq!(
        decoded.listener.as_ref().map(AsRawFd::as_raw_fd),
        listener_fd
    );
    let bedrock = decoded.take_bedrock().expect("bedrock sockets");
    assert_eq!(Some(bedrock.udp.as_raw_fd()), udp_fd);
    assert!(bedrock.signaling.is_none());
    let connections = std::mem::take(&mut decoded.connections);
    let [c] = <[Handed; 1]>::try_from(connections).expect("one connection");
    assert_eq!(vec![c.stream.as_raw_fd()], streams);
    assert_eq!(c.profile.name, "Alex");
    assert_eq!(c.profile.id, Uuid(0x1234_5678_9abc_def0));
    assert_eq!(c.address.to_string(), "203.0.113.7:51234");
    assert_eq!(c.info, ClientInfo::default());
    assert_eq!(c.brand.as_deref(), Some("vanilla"));
    assert_eq!(c.standing, Some(Standing::from_bits(1)));
    assert_eq!(c.client_version, Some(776));
    assert_eq!(c.threshold, 256);
    assert_eq!(c.read_cipher, Some([7; 32]));
    assert_eq!(c.write_cipher, Some([9; 32]));
    assert_eq!(c.pending, vec![1, 2, 3]);
    assert_eq!(c.virtual_host, Some(long_host()));
}

/// The package of three players, the second one's part changed by `damage`, read again: the
/// names of the players it keeps and what it says about the others.
fn read_with_damage(damage: impl FnOnce(&mut Vec<u8>, usize)) -> (Vec<String>, Vec<String>) {
    let mut package = Package::default();
    let mut clients = Vec::new();
    for (i, name) in ["Alex", "Steve", "Efe"].into_iter().enumerate() {
        let (_, server, client) = pair();
        let mut c = handed(server, None, 256);
        name.clone_into(&mut c.profile.name);
        c.client_version = i32::try_from(i).ok();
        package.connections.push(c);
        clients.push(client);
    }
    let mut data = package.encode();
    let steve = data
        .windows(5)
        .position(|w| w == b"Steve")
        .expect("the second player");
    damage(&mut data, steve);
    let mut owned: Vec<OwnedFd> = std::mem::take(&mut package.connections)
        .into_iter()
        .map(|c| OwnedFd::from(c.stream))
        .collect();
    let mut decoded = Package::decode(&data, |fd| {
        let at = owned.iter().position(|o| o.as_raw_fd() == fd)?;
        Some(owned.swap_remove(at))
    })
    .expect("the package itself is fine");
    for c in &decoded.connections {
        let order = ["Alex", "Steve", "Efe"];
        let at = order.iter().position(|n| *n == c.profile.name);
        let version = at.and_then(|i| i32::try_from(i).ok());
        // Where the versions are is unknown once players after a broken one are lost.
        let known = decoded.lost.len() < 2;
        assert_eq!(c.client_version, version.filter(|_| known));
    }
    let kept = std::mem::take(&mut decoded.connections);
    (
        kept.into_iter().map(|c| c.profile.name).collect(),
        std::mem::take(&mut decoded.lost),
    )
}

#[test]
fn one_unreadable_connection_does_not_cost_the_others() {
    // The length of the name: everything after it is read from the wrong place.
    let (kept, lost) = read_with_damage(|data, name| {
        if let Some(len) = name.checked_sub(1).and_then(|at| data.get_mut(at)) {
            *len = 200;
        }
    });
    assert_eq!(kept, ["Alex", "Efe"]);
    assert!(lost.len() == 1 && lost.iter().all(|l| l.starts_with("Steve: ")));

    // A descriptor that is not there (before the UUID and the name's length).
    let no_socket = |data: &mut Vec<u8>, name: usize| {
        let at = name.saturating_sub(21);
        if let Some(fd) = data.get_mut(at..at.saturating_add(4)) {
            fd.copy_from_slice(&(-1i32).to_be_bytes());
        }
    };
    let (kept, lost) = read_with_damage(no_socket);
    assert_eq!(kept, ["Alex", "Efe"]);
    assert!(lost.len() == 1 && lost.iter().all(|l| l.starts_with("Steve: ")));
}

#[test]
fn package_without_an_index_keeps_who_it_can() {
    let cut = |data: &mut Vec<u8>| data.truncate(data.len().saturating_sub(INDEX.len()));
    let (kept, lost) = read_with_damage(|data, _| cut(data));
    assert_eq!(kept, ["Alex", "Steve", "Efe"]);
    assert_eq!(lost, Vec::<String>::new());
    let (kept, lost) = read_with_damage(|data, name| {
        cut(data);
        if let Some(len) = name.checked_sub(1).and_then(|at| data.get_mut(at)) {
            *len = 200;
        }
    });
    assert_eq!(kept, ["Alex"]);
    assert_eq!(lost.len(), 2);
}

#[test]
fn package_of_format_1_is_read() {
    // 0.1.0-beta.14: magic, listener, no connections.
    let mut data = b"SSHO\x01".to_vec();
    data.extend_from_slice(&(-1i32).to_be_bytes());
    data.push(0);
    let package = Package::decode(&data, |_| None).expect("format 1");
    assert!(package.listener.is_none() && package.bedrock.is_none());
    assert_eq!(package.players(), 0);
}

#[test]
fn package_of_another_format_is_refused() {
    let mut data = MAGIC.to_vec();
    if let Some(version) = data.last_mut() {
        *version = FORMAT.wrapping_add(7);
    }
    data.extend_from_slice(&(-1i32).to_be_bytes());
    assert!(Package::decode(&data, |_| None).is_err());
}

#[test]
fn truncated_package_is_refused() {
    let mut data = MAGIC.to_vec();
    data.extend_from_slice(&2i32.to_be_bytes());
    let mut asked = Vec::new();
    let package = Package::decode(&data, |fd| {
        asked.push(fd);
        None
    });
    assert!(package.is_err());
    // It asked for the listener it names before it found the package cut short.
    assert_eq!(asked, [2]);
}

#[test]
fn farewell_is_encrypted_and_compressed_like_the_stream() {
    let (_listener, server, mut client) = pair();
    let state = Cfb8::new(&[5; 16]).state();
    let mut package = Package::default();
    package.connections.push(handed(server, Some(state), 0));
    let reason = Component::text("Updating");
    package.kick(&reason);
    let frame = read_packet(&mut client, Some(&state), 0);
    match ClientboundPlay::decode(&frame).expect("packet") {
        ClientboundPlay::Disconnect(d) => assert_eq!(d.reason, reason),
        other => panic!("not a disconnect: {other:?}"),
    }
}

#[test]
fn dropped_package_tells_the_players() {
    let (_listener, server, mut client) = pair();
    let mut package = Package::default();
    package.connections.push(handed(server, None, -1));
    drop(package);
    let frame = read_packet(&mut client, None, -1);
    match ClientboundPlay::decode(&frame).expect("packet") {
        ClientboundPlay::Disconnect(d) => assert_eq!(d.reason, failed_message()),
        other => panic!("not a disconnect: {other:?}"),
    }
}

#[test]
fn other_protocol_gets_no_farewell() {
    let (_listener, server, _client) = pair();
    let mut c = handed(server, None, -1);
    c.protocol = hybrid_protocol::PROTOCOL_VERSION.wrapping_sub(1);
    assert!(c.farewell(&Component::text("x")).is_none());
}

#[test]
fn new_program_sits_next_to_the_program() {
    assert_eq!(
        new_program(Path::new("/srv/mc/hybrid")),
        PathBuf::from("/srv/mc/hybrid.new")
    );
    assert!(check(Path::new("/nonexistent/hybrid.new")).is_err());
}
