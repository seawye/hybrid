//! The voice protocol against packets the Simple Voice Chat mod's own code wrote (recorded with
//! the secret [`SECRET`] for the player [`PLAYER`]), and the routing over real sockets.

#![allow(clippy::disallowed_methods, reason = "tests start plain threads")]

use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::crypt::Key;
use super::wire::{self, GroupKind, Serverbound, Sound, UdpIn, channel};
use super::*;

const PLAYER: u128 = 0x0f1e2d3c_4b5a_6978_8796_a5b4c3d2e1f0;
const GROUP: u128 = 0x11111111_2222_4333_8444_555555555555;
const SECRET: [u8; 16] = [
    3, 10, 17, 24, 31, 38, 45, 52, 59, 66, 73, 80, 87, 94, 101, 108,
];

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn to_hex(b: &[u8]) -> String {
    use std::fmt::Write;
    b.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[test]
fn decodes_the_mods_plugin_messages() {
    let d = |c, h| Serverbound::decode(c, &hex(h));
    assert_eq!(
        d(channel::REQUEST_SECRET, "00000014"),
        Some(Serverbound::RequestSecret { version: 20 })
    );
    assert_eq!(
        d(channel::UPDATE_STATE, "01"),
        Some(Serverbound::UpdateState { disabled: true })
    );
    assert_eq!(
        d(channel::CREATE_GROUP, "07467269656e6473010270770001"),
        Some(Serverbound::CreateGroup {
            name: "Friends".into(),
            password: Some("pw".into()),
            kind: GroupKind::Open,
        })
    );
    assert_eq!(
        d(channel::CREATE_GROUP, "04536f6c6f000002"),
        Some(Serverbound::CreateGroup {
            name: "Solo".into(),
            password: None,
            kind: GroupKind::Isolated,
        })
    );
    assert_eq!(
        d(
            channel::JOIN_GROUP,
            "1111111122224333844455555555555501027077"
        ),
        Some(Serverbound::JoinGroup {
            group: GROUP,
            password: Some("pw".into()),
        })
    );
    assert_eq!(d(channel::LEAVE_GROUP, ""), Some(Serverbound::LeaveGroup));
    // Trailing bytes and truncated bodies are rejected.
    assert_eq!(d(channel::REQUEST_SECRET, "0000001400"), None);
    assert_eq!(d(channel::REQUEST_SECRET, "000000"), None);
}

/// Decrypts a recorded serverbound datagram of [`PLAYER`].
fn open(datagram: &str) -> Vec<u8> {
    let mut d = hex(datagram);
    let (player, payload) = wire::split_datagram(&mut d).unwrap();
    assert_eq!(player, PLAYER);
    Key::new(&SECRET).unwrap().open(payload).unwrap().to_vec()
}

#[test]
fn decrypts_the_mods_datagrams() {
    let auth = open(
        "ff0f1e2d3c4b5a69788796a5b4c3d2e1f03d66cca6a8920f58e5ec895c3f8f27290dd6a62221efa5c4aa4b19\
         040c2d5a46df32d0055f5ae42f7be8d6204b0cd2b19a71c3d1c6c94b706f39be2330cb",
    );
    assert_eq!(
        UdpIn::decode(&auth),
        Some(UdpIn::Authenticate {
            player: PLAYER,
            secret: SECRET
        })
    );
    let check = open(
        "ff0f1e2d3c4b5a69788796a5b4c3d2e1f01dc8ad8a76f4d686f9bf89de77001112ed6684dc6e26a6716c5b89\
         c014b0",
    );
    assert_eq!(UdpIn::decode(&check), Some(UdpIn::ConnectionCheck));
    let keep_alive = open(
        "ff0f1e2d3c4b5a69788796a5b4c3d2e1f01d30e95de153593f3b100fd87ec201a2f5de36f2dd91e655afb42e\
         ab336a",
    );
    assert_eq!(UdpIn::decode(&keep_alive), Some(UdpIn::KeepAlive));
    let mic = open(
        "ff0f1e2d3c4b5a69788796a5b4c3d2e1f031977e81e2e34ecdbbffd10764dce1398f3008d25221f4c9f099b6\
         0727c1a8c17f730e916cb5eda78c1573c0f06ac924365d",
    );
    assert_eq!(
        UdpIn::decode(&mic),
        Some(UdpIn::Mic {
            data: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            sequence: 42,
            whispering: true
        })
    );
    // A flipped bit fails the tag.
    let mut d = hex(
        "ff0f1e2d3c4b5a69788796a5b4c3d2e1f01d30e95de153593f3b100fd87ec201a2f5de36f2dd91e655afb42e\
         ab336b",
    );
    let (_, payload) = wire::split_datagram(&mut d).unwrap();
    assert!(Key::new(&SECRET).unwrap().open(payload).is_none());
}

/// A clientbound datagram with the nonce `n` (0, 0, ..., n).
fn sealed(plain: &[u8], n: u8) -> String {
    let mut nonce = [0u8; wire::IV_LEN];
    nonce[wire::IV_LEN - 1] = n;
    let mut out = Vec::new();
    assert!(Key::new(&SECRET).unwrap().seal(plain, nonce, &mut out));
    to_hex(&out)
}

/// The server's packets as the mod's own code read them back (the interop harness decoded each
/// with the mod's classes: the secret packet with port -1, codec `AUDIO`, distance 48, keep-alive
/// 1000, groups on, host `voice.example:24454`; the states, the joined and added group; the
/// player, group and location sounds and two empty packets decrypted with [`SECRET`]).
const VERIFIED: [(&str, &str); 10] = [
    (
        "tcp_secret",
        "030a11181f262d343b424950575e656cffffffff0f1e2d3c4b5a69788796a5b4c3d2e1f001000004004048000000000000000003e80113766f6963652e6578616d706c653a323434353400",
    ),
    (
        "tcp_state",
        "00010f1e2d3c4b5a69788796a5b4c3d2e1f004416c65780111111111222243338444555555555555",
    ),
    (
        "tcp_states",
        "0000000200010f1e2d3c4b5a69788796a5b4c3d2e1f004416c6578011111111122224333844455555555555501000f1e2d3c4b5a69788796a5b4c3d2e1f005537465766500",
    ),
    ("tcp_joined_group", "011111111122224333844455555555555500"),
    (
        "tcp_add_group",
        "1111111122224333844455555555555507467269656e64730100000002",
    ),
    (
        "udp_sound0",
        "ff4e00000000000000000000000108e15cd2e55b03d7262c052f0268158c283794d08947defc48b275149dace6ad99268941e37a9ef269bb7dc79479df94de5bdcf1472023a031040d332201c4655630",
    ),
    (
        "udp_sound1",
        "ff4900000000000000000000000109e15cd2e55b03d7262c052f0268158c283794d08947defc48b275149dace6ad9927814b1b85610d9644823a931bf754c3477a9662844d821f7b2fab5b",
    ),
    (
        "udp_sound2",
        "ff640000000000000000000000010ee15cd2e55b03d7262c052f0268158c283794d08947defc48b275149dace6ad991a7849e47a9ef269fb2dc7933b9f94de9afc05dc308d330ab689ae67076ac3af9a3f7778621defed0a4b0bac25ab58616ad1d25123a980",
    ),
    (
        "udp_ack",
        "ff1d00000000000000000000000282a065fa3c5a77a0742c8d7ecd7470e6f3",
    ),
    (
        "udp_keep_alive",
        "ff1d000000000000000000000003ce84be228983cafcfbc48411322a65f188",
    ),
];

/// The server's packets: the secret, states and groups, and sounds sealed with fixed nonces.
fn encodings() -> Vec<(&'static str, String)> {
    let state = wire::State {
        disabled: false,
        disconnected: true,
        uuid: PLAYER,
        name: "Alex",
        group: Some(GROUP),
    };
    let steve = wire::State {
        group: None,
        disconnected: false,
        disabled: true,
        name: "Steve",
        ..state
    };
    let mut out = vec![
        (
            "tcp_secret",
            to_hex(&wire::secret(&wire::SecretInfo {
                secret: SECRET,
                port: -1,
                player: PLAYER,
                codec: 1,
                mtu: 1024,
                distance: 48.0,
                keep_alive: 1000,
                groups: true,
                host: "voice.example:24454",
                allow_recording: false,
            })),
        ),
        ("tcp_state", to_hex(&wire::state(&state))),
        (
            "tcp_states",
            to_hex(&wire::states([state, steve].into_iter())),
        ),
        (
            "tcp_joined_group",
            to_hex(&wire::joined_group(Some(GROUP), false)),
        ),
        (
            "tcp_add_group",
            to_hex(&wire::add_group(&wire::GroupInfo {
                id: GROUP,
                name: "Friends",
                has_password: true,
                persistent: false,
                hidden: false,
                kind: GroupKind::Isolated,
            })),
        ),
    ];
    let sounds = [
        Sound::Player {
            sender: PLAYER,
            data: &[9, 8, 7],
            sequence: 7,
            distance: 48.0,
            whispering: true,
        },
        Sound::Group {
            sender: PLAYER,
            data: &[1, 2],
            sequence: -3,
        },
        Sound::Location {
            sender: PLAYER,
            pos: [1.5, 64.0, -7.25],
            data: &[5],
            sequence: 99,
            distance: 24.0,
        },
    ];
    for (name, s) in ["udp_sound0", "udp_sound1", "udp_sound2"]
        .into_iter()
        .zip(sounds)
    {
        let mut plain = Vec::new();
        s.write(&mut plain);
        out.push((name, sealed(&plain, 1)));
    }
    out.push(("udp_ack", sealed(&[wire::udp::AUTHENTICATE_ACK], 2)));
    out.push(("udp_keep_alive", sealed(&[wire::udp::KEEP_ALIVE], 3)));
    out
}

#[test]
fn writes_what_the_mod_reads() {
    let out = encodings();
    assert_eq!(out.len(), VERIFIED.len());
    for ((name, got), (want_name, want)) in out.iter().zip(VERIFIED) {
        assert_eq!((*name, got.as_str()), (want_name, want));
    }
}

/// Prints the server's encodings for the interop harness (`cargo test -- --ignored`).
#[test]
#[ignore = "produces input for the interop harness"]
fn print_for_harness() {
    for (name, hex) in encodings() {
        println!("{name} {hex}");
    }
}

/// A game player for the routing test.
struct FakeLink {
    body: Mutex<Option<VoiceBody>>,
    sent: Mutex<Vec<(&'static str, Vec<u8>)>>,
}

impl VoiceLink for FakeLink {
    fn body(&self) -> Option<VoiceBody> {
        *self.body.lock().unwrap()
    }
    fn send(&self, channel: &'static str, data: Vec<u8>) {
        self.sent.lock().unwrap().push((channel, data));
    }
    fn message(&self, _text: &str) {}
}

fn link(world: u64, x: f64) -> Arc<FakeLink> {
    Arc::new(FakeLink {
        body: Mutex::new(Some(VoiceBody {
            world,
            pos: [x, 64.0, 0.0],
            spectator: false,
        })),
        sent: Mutex::new(Vec::new()),
    })
}

/// A client with the mod: its socket and secret.
struct Client {
    uuid: u128,
    socket: UdpSocket,
    key: Key,
    secret: [u8; 16],
    n: u8,
}

impl Client {
    fn send(&mut self, plain: &[u8], to: std::net::SocketAddr) {
        self.n += 1;
        let mut nonce = [0u8; wire::IV_LEN];
        nonce[wire::IV_LEN - 1] = self.n;
        let mut out = Vec::new();
        assert!(self.key.seal(plain, nonce, &mut out));
        let mut d = vec![wire::MAGIC];
        d.extend_from_slice(&self.uuid.to_be_bytes());
        d.extend_from_slice(&out[1..]);
        self.socket.send_to(&d, to).unwrap();
    }

    /// The next packet id the server sent, `None` after a short wait.
    fn receive(&self) -> Option<Vec<u8>> {
        let mut buf = [0u8; 2048];
        let (n, _) = self.socket.recv_from(&mut buf).ok()?;
        let d = &mut buf[..n];
        assert_eq!(d[0], wire::MAGIC);
        let mut r = super::codec::Reader::new(&d[1..]);
        let len = usize::try_from(r.varint().unwrap()).unwrap();
        let start = n - len;
        Some(self.key.open(&mut d[start..]).unwrap().to_vec())
    }

    /// The packets until none comes for a while, keep-alives left out.
    fn drain(&self) -> Vec<Vec<u8>> {
        std::iter::from_fn(|| self.receive())
            .filter(|p| p[0] != wire::udp::KEEP_ALIVE)
            .collect()
    }
}

fn connect(voice: &Voice, uuid: u128, link: &Arc<FakeLink>) -> Client {
    voice.message(uuid, channel::REQUEST_SECRET, &20i32.to_be_bytes());
    let deadline = Instant::now() + Duration::from_secs(5);
    let secret = loop {
        let sent = link.sent.lock().unwrap().clone();
        if let Some((_, s)) = sent.iter().find(|(c, _)| *c == channel::SECRET) {
            break <[u8; 16]>::try_from(&s[..16]).unwrap();
        }
        assert!(Instant::now() < deadline, "no secret");
        std::thread::sleep(Duration::from_millis(5));
    };
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut c = Client {
        uuid,
        socket,
        key: Key::new(&secret).unwrap(),
        secret,
        n: 0,
    };
    let server = std::net::SocketAddr::from(([127, 0, 0, 1], voice.port()));
    let mut auth = vec![wire::udp::AUTHENTICATE];
    auth.extend_from_slice(&uuid.to_be_bytes());
    auth.extend_from_slice(&c.secret);
    c.send(&auth, server);
    assert_eq!(c.receive().unwrap(), [wire::udp::AUTHENTICATE_ACK]);
    c.send(&[wire::udp::CONNECTION_CHECK], server);
    assert_eq!(c.receive().unwrap(), [wire::udp::CONNECTION_CHECK_ACK]);
    c
}

/// The last message the voice thread sent to `link` on `channel`, waiting up to five seconds
/// for it: the voice thread handles plugin messages asynchronously.
fn sent_on(link: &FakeLink, channel: &str) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let sent = link.sent.lock().unwrap().clone();
        if let Some((_, data)) = sent.iter().rev().find(|(c, _)| *c == channel) {
            return data.clone();
        }
        assert!(Instant::now() < deadline, "nothing sent on {channel}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Players in range hear each other, not one far away or one in another world.
#[test]
fn relays_voices_in_range_only() {
    let voice = Voice::start(
        VoiceSettings {
            bind: "127.0.0.1:0".parse().unwrap(),
            announced_port: -1,
            host: String::new(),
            max_distance: 48.0,
            whisper_distance: 24.0,
            groups: true,
            codec: 0,
            mtu: 1024,
            keep_alive_ms: 1000,
            allow_recording: true,
            spectator_interaction: false,
        },
        Arc::new(NoHooks),
    )
    .unwrap();
    let links = [
        link(0, 0.0),
        link(0, 30.0),
        link(0, 100.0),
        link(1, 0.0),
        link(0, 10.0),
    ];
    for (i, l) in links.iter().enumerate() {
        voice.join(i as u128 + 1, format!("p{i}"), Arc::clone(l) as _);
    }
    let mut clients: Vec<Client> = links
        .iter()
        .enumerate()
        .map(|(i, l)| connect(&voice, i as u128 + 1, l))
        .collect();
    // Let the voice thread read the positions.
    std::thread::sleep(Duration::from_millis(120));
    let server = std::net::SocketAddr::from(([127, 0, 0, 1], voice.port()));
    let mic = |whisper: bool| {
        let mut p = vec![wire::udp::MIC];
        p.extend_from_slice(&[3, 0xAA, 0xBB, 0xCC]);
        p.extend_from_slice(&5i64.to_be_bytes());
        p.push(u8::from(whisper));
        p
    };
    clients[0].send(&mic(false), server);
    let heard: Vec<usize> = (1..5).filter(|i| !clients[*i].drain().is_empty()).collect();
    assert_eq!(heard, [1, 4], "the players in range in the same world");
    let packet = clients[1].drain();
    assert_eq!(packet, Vec::<Vec<u8>>::new());
    // Whispering reaches 24 blocks: nobody here.
    clients[0].send(&mic(true), server);
    assert_eq!(clients[1].drain(), Vec::<Vec<u8>>::new());
    // A group: player 3 (other world) and player 1 talk inside it from anywhere.
    voice.message(
        1,
        channel::CREATE_GROUP,
        &hex("07467269656e6473010270770000"),
    );
    let joined = sent_on(&links[0], channel::JOINED_GROUP);
    let group = u128::from_be_bytes(joined[1..17].try_into().unwrap());
    let mut join = group.to_be_bytes().to_vec();
    join.extend_from_slice(&hex("01027077"));
    voice.message(4, channel::JOIN_GROUP, &join);
    sent_on(&links[3], channel::JOINED_GROUP);
    clients[0].send(&mic(false), server);
    let got = clients[3].drain();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0][0], wire::udp::GROUP_SOUND);
    // A normal group keeps the voice inside.
    assert_eq!(clients[1].drain(), Vec::<Vec<u8>>::new());
    // A wrong password is refused.
    let mut wrong = group.to_be_bytes().to_vec();
    wrong.extend_from_slice(&hex("01027878"));
    voice.message(2, channel::JOIN_GROUP, &wrong);
    let refused = sent_on(&links[1], channel::JOINED_GROUP);
    assert_eq!(refused, [0, 1]);
    let status = voice.status();
    assert_eq!(status.players.len(), 5);
    assert_eq!(status.groups, 1);
    assert!(status.players.iter().all(|p| p.connected));
}

/// The voice thread's CPU time (user + system) in clock ticks, from `/proc`.
fn voice_thread_ticks() -> u64 {
    for task in std::fs::read_dir("/proc/self/task").unwrap() {
        let dir = task.unwrap().path();
        let comm = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
        if comm.trim() == "hybrid-voice" {
            let stat = std::fs::read_to_string(dir.join("stat")).unwrap();
            let after = &stat[stat.rfind(')').unwrap() + 2..];
            let f: Vec<&str> = after.split(' ').collect();
            return f[11].parse::<u64>().unwrap() + f[12].parse::<u64>().unwrap();
        }
    }
    panic!("no voice thread");
}

fn rss_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmRSS:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// Ten players next to each other talk at once for ten seconds (50 frames of 60 bytes per
/// second each, every frame relayed to the nine others): the voice thread's CPU share and the
/// memory the voice chat added. `cargo test --profile release-fast -p hybrid-voice voice::tests::ten_talking -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn ten_talking() {
    const BOTS: usize = 10;
    const SECONDS: u64 = 10;
    let before = rss_kib();
    let voice = Voice::start(
        VoiceSettings {
            bind: "127.0.0.1:0".parse().unwrap(),
            announced_port: -1,
            host: String::new(),
            max_distance: 48.0,
            whisper_distance: 24.0,
            groups: true,
            codec: 0,
            mtu: 1024,
            keep_alive_ms: 1000,
            allow_recording: true,
            spectator_interaction: false,
        },
        Arc::new(NoHooks),
    )
    .unwrap();
    let links: Vec<_> = (0..BOTS).map(|i| link(0, i as f64)).collect();
    for (i, l) in links.iter().enumerate() {
        voice.join(i as u128 + 1, format!("bot{i}"), Arc::clone(l) as _);
    }
    let clients: Vec<Client> = links
        .iter()
        .enumerate()
        .map(|(i, l)| connect(&voice, i as u128 + 1, l))
        .collect();
    std::thread::sleep(Duration::from_millis(120));
    let server = std::net::SocketAddr::from(([127, 0, 0, 1], voice.port()));
    let ticks = voice_thread_ticks();
    let start = Instant::now();
    let received = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let threads: Vec<_> = clients
        .into_iter()
        .map(|c| {
            let received = Arc::clone(&received);
            std::thread::spawn(move || {
                c.socket
                    .set_read_timeout(Some(Duration::from_millis(1)))
                    .unwrap();
                let mut frame = vec![wire::udp::MIC, 60];
                frame.extend_from_slice(&[0x55; 60]);
                frame.extend_from_slice(&0i64.to_be_bytes());
                frame.push(0);
                let mut buf = [0u8; 2048];
                let mut next = Instant::now();
                let mut seq = 0i64;
                while start.elapsed() < Duration::from_secs(SECONDS) {
                    if Instant::now() >= next {
                        seq += 1;
                        let at = frame.len() - 9;
                        frame[at..at + 8].copy_from_slice(&seq.to_be_bytes());
                        // A fresh nonce per frame (the test client's own counter is a byte).
                        let mut nonce = [0u8; wire::IV_LEN];
                        nonce[..8].copy_from_slice(&seq.to_be_bytes());
                        let mut out = Vec::new();
                        assert!(c.key.seal(&frame, nonce, &mut out));
                        let mut d = vec![wire::MAGIC];
                        d.extend_from_slice(&c.uuid.to_be_bytes());
                        d.extend_from_slice(&out[1..]);
                        c.socket.send_to(&d, server).unwrap();
                        next += Duration::from_millis(20);
                    }
                    while c.socket.recv_from(&mut buf).is_ok() {
                        received.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    let elapsed = start.elapsed().as_secs_f64();
    let cpu = (voice_thread_ticks() - ticks) as f64 / 100.0;
    let status = voice.status();
    let after = rss_kib();
    println!(
        "{BOTS} bots, {elapsed:.1} s: voice thread CPU {cpu:.2} s = {:.2} % of one core; \
         {} packets in, {} out, {} received by the bots; RSS +{} KiB (whole test process)",
        cpu / elapsed * 100.0,
        status.packets_in,
        status.packets_out,
        received.load(std::sync::atomic::Ordering::Relaxed),
        after.saturating_sub(before)
    );
}
