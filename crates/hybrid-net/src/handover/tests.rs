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
        threshold,
        read_cipher: Some([7; 32]),
        write_cipher,
        pending: vec![1, 2, 3],
        virtual_host: Some("play.example.org:25565".to_owned()),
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
    assert_eq!(c.threshold, 256);
    assert_eq!(c.read_cipher, Some([7; 32]));
    assert_eq!(c.write_cipher, Some([9; 32]));
    assert_eq!(c.pending, vec![1, 2, 3]);
    assert_eq!(c.virtual_host.as_deref(), Some("play.example.org:25565"));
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
