//! NetherNet LAN discovery end to end, with the packet format written here from the protocol
//! description (not from the frontend's code): a discovery request gets the server data, and an
//! offer without identity sent in reliable discovery packets from a private address opens a
//! session that answers over WebRTC, even with `online-mode`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use hmac::Mac;
use sha2::Digest;
use str0m::channel::ChannelId;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::UdpSocket;

const CLIENT_ID: u64 = 0x0102_0304_0506_0708;

fn key() -> [u8; 32] {
    sha2::Sha256::digest(0xdead_beef_u64.to_le_bytes()).into()
}

fn seal(payload: &[u8]) -> Vec<u8> {
    let key = key();
    let mut mac = <hmac::Hmac<sha2::Sha256> as hmac::KeyInit>::new_from_slice(&key).unwrap();
    mac.update(payload);
    let mut out = mac.finalize().into_bytes().to_vec();
    let mut body = payload.to_vec();
    let pad = 16 - body.len() % 16;
    body.resize(body.len() + pad, u8::try_from(pad).unwrap());
    let aes = aes::Aes256::new(GenericArray::from_slice(&key));
    for block in body.as_chunks_mut::<16>().0 {
        aes.encrypt_block(GenericArray::from_mut_slice(block));
    }
    out.extend(body);
    out
}

fn open(datagram: &[u8]) -> Vec<u8> {
    let key = key();
    let aes = aes::Aes256::new(GenericArray::from_slice(&key));
    let mut body = datagram[32..].to_vec();
    for block in body.as_chunks_mut::<16>().0 {
        aes.decrypt_block(GenericArray::from_mut_slice(block));
    }
    let pad = usize::from(*body.last().unwrap());
    body.truncate(body.len() - pad);
    let mut mac = <hmac::Hmac<sha2::Sha256> as hmac::KeyInit>::new_from_slice(&key).unwrap();
    mac.update(&body);
    mac.verify_slice(&datagram[..32]).expect("checksum");
    body
}

fn packet(id: u16, sender: u64, body: &[u8]) -> Vec<u8> {
    let mut p = u16::try_from(20 + body.len())
        .unwrap()
        .to_le_bytes()
        .to_vec();
    p.extend_from_slice(&id.to_le_bytes());
    p.extend_from_slice(&sender.to_le_bytes());
    p.extend_from_slice(&1u64.to_le_bytes());
    p.extend_from_slice(body);
    p
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn varuint(b: &[u8], at: &mut usize) -> u32 {
    let mut v = 0u32;
    for shift in (0..35).step_by(7) {
        let byte = b[*at];
        *at += 1;
        v |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            break;
        }
    }
    v
}

fn string(b: &[u8], at: &mut usize) -> String {
    let len = usize::try_from(varuint(b, at)).unwrap();
    let s = String::from_utf8(b[*at..*at + len].to_vec()).unwrap();
    *at += len;
    s
}

fn zigzag(v: u32) -> i32 {
    i32::try_from(v >> 1).unwrap() ^ -i32::try_from(v & 1).unwrap()
}

async fn receive(socket: &UdpSocket) -> Vec<u8> {
    let mut buf = vec![0u8; 65536];
    let (n, _) = tokio::time::timeout(Duration::from_secs(5), socket.recv_from(&mut buf))
        .await
        .expect("a discovery packet in time")
        .unwrap();
    open(&buf[..n])
}

/// A free UDP port on the loopback interface.
fn free_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn start() -> (hybrid_bedrock::Frontend, SocketAddr) {
    let lan = SocketAddr::from(([127, 0, 0, 1], free_port()));
    let config = hybrid_bedrock::BedrockConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        online_mode: true,
        world_name: "Lan World".into(),
        lan_discovery: Some(lan),
        ..hybrid_bedrock::BedrockConfig::default()
    };
    let connector: hybrid_bedrock::Connector = Arc::new(|_, _| {
        let (to_server, _) = tokio::sync::mpsc::channel(1);
        let (_, from_server) = hybrid_net::body_channel(1, 1);
        hybrid_net::VirtualConnection {
            to_server,
            from_server,
        }
    });
    let status = Arc::new(hybrid_bedrock::Status::new("LAN Test\nsecond line", 20));
    status.set_online(3);
    let frontend = hybrid_bedrock::Frontend::start(config, connector, status, 1).unwrap();
    (frontend, lan)
}

/// Sends a request until the discovery task (it binds in the background) answers; returns
/// the server's id and its server data.
async fn discover(socket: &UdpSocket, lan: SocketAddr) -> (u64, Vec<u8>) {
    for _ in 0..50 {
        socket
            .send_to(&seal(&packet(0, CLIENT_ID, &[])), lan)
            .await
            .unwrap();
        let mut buf = vec![0u8; 4096];
        if let Ok(Ok((n, _))) =
            tokio::time::timeout(Duration::from_millis(200), socket.recv_from(&mut buf)).await
        {
            let p = open(&buf[..n]);
            assert_eq!(u16::from_le_bytes([p[2], p[3]]), 1, "a response");
            let hex = &p[24..];
            assert_eq!(
                usize::try_from(u32::from_le_bytes(p[20..24].try_into().unwrap())).unwrap(),
                hex.len()
            );
            let data = (0..hex.len())
                .step_by(2)
                .map(|i| {
                    u8::from_str_radix(std::str::from_utf8(&hex[i..i + 2]).unwrap(), 16).unwrap()
                })
                .collect();
            return (u64_at(&p, 4), data);
        }
    }
    panic!("no discovery response");
}

/// A reliable packet carrying `text` to `server`.
fn reliable(server: u64, sequence: u64, text: &str) -> Vec<u8> {
    let mut message = server.to_le_bytes().to_vec();
    message.extend_from_slice(&u32::try_from(text.len().min(1140)).unwrap().to_le_bytes());
    message.extend_from_slice(text.as_bytes());
    let mut body = server.to_le_bytes().to_vec();
    body.extend_from_slice(&7u64.to_le_bytes());
    body.extend_from_slice(&sequence.to_le_bytes());
    body.extend(packet(2, CLIENT_ID, &message));
    seal(&packet(3, CLIENT_ID, &body))
}

/// The signals the server sends until `want` arrived, acknowledging each.
async fn signals(socket: &UdpSocket, lan: SocketAddr, server: u64, want: &str) -> Vec<String> {
    let mut got = Vec::new();
    while !got.iter().any(|s: &String| s.starts_with(want)) {
        let p = receive(socket).await;
        let id = u16::from_le_bytes([p[2], p[3]]);
        assert_eq!(u64_at(&p, 4), server);
        match id {
            // Acknowledgement of the offer.
            4 => assert_eq!(u64_at(&p, 20), CLIENT_ID),
            3 => {
                assert_eq!(u64_at(&p, 20), CLIENT_ID);
                let (nonce, sequence) = (u64_at(&p, 28), u64_at(&p, 36));
                let inner = &p[44..];
                assert_eq!(u16::from_le_bytes([inner[2], inner[3]]), 2);
                assert_eq!(u64_at(inner, 20), CLIENT_ID);
                got.push(String::from_utf8(inner[32..].to_vec()).unwrap());
                let mut ack = server.to_le_bytes().to_vec();
                ack.extend_from_slice(&nonce.to_le_bytes());
                ack.extend_from_slice(&sequence.to_le_bytes());
                socket
                    .send_to(&seal(&packet(4, CLIENT_ID, &ack)), lan)
                    .await
                    .unwrap();
            }
            other => panic!("unexpected packet {other}"),
        }
    }
    got
}

fn drain(
    client: &mut Rtc,
    out: &mut Vec<Vec<u8>>,
    opened: &mut Option<ChannelId>,
    got: &mut Vec<Vec<u8>>,
) -> Instant {
    loop {
        match client.poll_output().unwrap() {
            Output::Timeout(t) => return t,
            Output::Transmit(t) => out.push(t.contents.into()),
            Output::Event(Event::ChannelOpen(id, label)) if label == "ReliableDataChannel" => {
                *opened = Some(id);
            }
            Output::Event(Event::ChannelData(d)) => got.push(d.data),
            Output::Event(_) => {}
        }
    }
}

#[test]
fn lan_discovery_answers_and_signals_a_session() {
    // The frontend runs its own runtime: it starts outside the test's.
    let (frontend, lan) = start();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(join(frontend.local_addr(), lan));
    frontend.shutdown();
}

async fn join(game: SocketAddr, lan: SocketAddr) {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let (server, data) = discover(&socket, lan).await;
    let mut at = 1;
    assert_eq!(data[0], 7, "server data version");
    assert_eq!(string(&data, &mut at), "LAN Test");
    let protocol = zigzag(varuint(&data, &mut at));
    assert_eq!(protocol, hybrid_bedrock::Version::latest().protocol);
    assert_eq!(
        string(&data, &mut at),
        hybrid_bedrock::Version::latest().name()
    );
    assert_eq!(string(&data, &mut at), "Lan World");
    assert_eq!(zigzag(varuint(&data, &mut at)), 3);
    assert_eq!(zigzag(varuint(&data, &mut at)), 20);

    // An offer without identity, in reliable packets from a private address.
    let rtc_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let client_addr = rtc_socket.local_addr().unwrap();
    let start = Instant::now();
    let mut client = Rtc::builder()
        .set_sctp_max_message_size(256 << 10)
        .build(start);
    client.add_local_candidate(Candidate::host(client_addr, "udp").unwrap());
    let mut api = client.sdp_api();
    let _ = api.add_channel("ReliableDataChannel".into());
    let (offer, pending) = api.apply().unwrap();
    // Like the game, the offer comes without candidates; they follow (trickle ICE), and the
    // server does not need them.
    let sdp = offer.to_sdp_string();
    let (candidates, rest): (Vec<&str>, Vec<&str>) = sdp
        .split_inclusive("\r\n")
        .partition(|l| l.starts_with("a=candidate"));
    assert_eq!(candidates.len(), 1);
    let offer = format!("CONNECTREQUEST 42 {}", rest.concat());
    // The offer is sent twice (a lost acknowledgement): the repeat must not open a second
    // session.
    for _ in 0..2 {
        socket
            .send_to(&reliable(server, 1, &offer), lan)
            .await
            .unwrap();
    }
    let candidate = format!(
        "CANDIDATEADD 42 {}",
        candidates[0].trim_end().trim_start_matches("a=")
    );
    socket
        .send_to(&reliable(server, 2, &candidate), lan)
        .await
        .unwrap();
    let got = signals(&socket, lan, server, "CANDIDATEADD").await;
    let answer = got
        .iter()
        .find_map(|s| s.strip_prefix("CONNECTRESPONSE 42 "))
        .expect("an answer");
    let candidate = got
        .iter()
        .find_map(|s| s.strip_prefix("CANDIDATEADD 42 "))
        .expect("a candidate");
    assert!(candidate.contains(" typ host "), "{candidate}");
    assert!(
        candidate.contains(&format!(" {} ", game.port())),
        "{candidate}"
    );
    let answer = str0m::change::SdpAnswer::from_sdp_string(answer).unwrap();
    client.sdp_api().accept_answer(pending, answer).unwrap();

    // ICE, DTLS and SCTP over real sockets, then the first game packet and its answer.
    let (mut opened, mut sent, mut got) = (None, false, Vec::new());
    let mut out = Vec::new();
    let mut buf = vec![0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(10);
    while got.is_empty() {
        assert!(Instant::now() < deadline, "no game answer over WebRTC");
        let wake = drain(&mut client, &mut out, &mut opened, &mut got);
        for d in out.drain(..) {
            rtc_socket.send_to(&d, game).await.unwrap();
        }
        if let (Some(id), false) = (opened, sent) {
            // request_network_settings, uncompressed: segment count, length, id 193, protocol.
            let mut message = vec![0u8, 6, 0xc1, 0x01];
            message.extend_from_slice(&protocol.to_be_bytes());
            client.channel(id).unwrap().write(true, &message).unwrap();
            sent = true;
            continue;
        }
        let wait = wake
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(50));
        match tokio::time::timeout(wait, rtc_socket.recv_from(&mut buf)).await {
            Ok(Ok((n, from))) => client
                .handle_input(Input::Receive(
                    Instant::now(),
                    Receive {
                        proto: Protocol::Udp,
                        source: from,
                        destination: client_addr,
                        contents: buf[..n].try_into().unwrap(),
                    },
                ))
                .unwrap(),
            _ => client.handle_input(Input::Timeout(Instant::now())).unwrap(),
        }
    }
    // network_settings (143).
    assert_eq!(got[0][0], 0, "one segment");
    assert_eq!(&got[0][2..4], &[0x8f, 0x01], "{:?}", got[0]);
}
