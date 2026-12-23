use super::*;

#[test]
fn identity_round_trip() {
    let key = <p384::SecretKey as p384::elliptic_curve::Generate>::generate();
    let fp = "sha-256 AA:BB:CC";
    let attr = server_identity(&key, "sha-256", "AA:BB:CC");
    let got = verify_identity(&attr, fp).ok();
    assert_eq!(got, Some(key.public_key()));
    assert!(verify_identity(&attr, "sha-256 AA:BB:CD").is_err());
}

/// A connection whose offer named `client_key`, and nothing received yet.
pub(crate) fn connection(client_key: Option<p384::PublicKey>) -> NetConn {
    let start = hybrid_platform::time::now();
    let addr: SocketAddr = "127.0.0.1:40001".parse().expect("addr");
    let mut client = Rtc::builder().build(start);
    let mut api = client.sdp_api();
    let _ = api.add_channel(RELIABLE.into());
    let (offer, _pending) = api.apply().expect("offer");
    let sdp = offer.to_sdp_string();
    let key = <p384::SecretKey as p384::elliptic_curve::Generate>::generate();
    let offer = parse_offer(&sdp).expect("offer parses");
    let connected = connect(&offer, addr, client_key, 1 << 20, &key, start);
    connected.expect("connect").0
}

/// Drains a client's output: datagrams for the server, received messages.
fn drain_client(client: &mut Rtc, out: &mut Vec<Vec<u8>>, got: &mut Vec<Vec<u8>>) -> Instant {
    loop {
        match client.poll_output().expect("client output") {
            Output::Timeout(t) => return t,
            Output::Transmit(t) => out.push(t.contents.into()),
            Output::Event(Event::ChannelData(d)) => got.push(d.data),
            Output::Event(_) => {}
        }
    }
}

/// A batch over 64 KiB crosses ICE, DTLS and SCTP in segments str0m accepts (#182: larger
/// segments were refused and the session stalled before `start_game`).
#[test]
fn large_batch_reaches_a_webrtc_client() {
    let start = hybrid_platform::time::now();
    let client_addr: SocketAddr = "127.0.0.1:40000".parse().expect("addr");
    let server_addr: SocketAddr = "127.0.0.1:40001".parse().expect("addr");
    let mut client = Rtc::builder()
        .set_sctp_max_message_size(MAX_MESSAGE)
        .build(start);
    client.add_local_candidate(Candidate::host(client_addr, "udp").expect("candidate"));
    let mut api = client.sdp_api();
    let _ = api.add_channel(RELIABLE.into());
    let (offer, pending) = api.apply().expect("offer");
    let sdp = offer.to_sdp_string();
    let parsed = parse_offer(&sdp).expect("offer parses");
    let key = <p384::SecretKey as p384::elliptic_curve::Generate>::generate();
    let (mut conn, answer) =
        connect(&parsed, server_addr, None, 1 << 20, &key, start).expect("connect");
    let answer = str0m::change::SdpAnswer::from_sdp_string(&answer).expect("answer parses");
    client
        .sdp_api()
        .accept_answer(pending, answer)
        .expect("answer accepted");

    let payload: Vec<u8> = (0..200_000u32)
        .map(|i| u8::try_from(i % 251).unwrap_or(0))
        .collect();
    let (mut now, mut sent, mut got) = (start, false, Vec::new());
    let mut segments: Vec<Vec<u8>> = Vec::new();
    let mut to_server = Vec::new();
    for _ in 0..4000 {
        let mut wake = drain_client(&mut client, &mut to_server, &mut got);
        for d in to_server.drain(..) {
            conn.receive(client_addr, &d, now).expect("server receive");
        }
        if conn.reliable.is_some() && !sent {
            conn.send_game(&payload);
            sent = true;
        }
        let mut to_client: Vec<Vec<u8>> = Vec::new();
        conn.flush(now, |_, d| to_client.push(d.to_vec()));
        assert_eq!(conn.closed(), None);
        for d in to_client {
            let contents = d.as_slice().try_into().expect("datagram");
            client
                .handle_input(Input::Receive(
                    now,
                    Receive {
                        proto: Protocol::Udp,
                        source: server_addr,
                        destination: client_addr,
                        contents,
                    },
                ))
                .expect("client receive");
            wake = drain_client(&mut client, &mut to_server, &mut got);
        }
        segments.append(&mut got);
        if segments.first().is_some_and(|s| s.first() == Some(&0))
            || segments.last().is_some_and(|s| s.first() == Some(&0))
        {
            break;
        }
        now += Duration::from_millis(5);
        if now >= wake {
            client
                .handle_input(Input::Timeout(now))
                .expect("client timeout");
        }
    }
    assert!(sent, "the reliable channel never opened");
    assert!(segments.iter().all(|s| s.len() <= 64 << 10));
    let counts: Vec<u8> = segments.iter().filter_map(|s| s.first().copied()).collect();
    assert_eq!(counts, vec![3, 2, 1, 0]);
    let joined: Vec<u8> = segments
        .iter()
        .flat_map(|s| s.get(1..).unwrap_or_default().iter().copied())
        .collect();
    assert_eq!(joined, payload);
}

/// A WebRTC client and the server's side of it, connected through [`Pair::step`].
struct Pair {
    client: Rtc,
    conn: NetConn,
    client_addr: SocketAddr,
    server_addr: SocketAddr,
    now: Instant,
    /// Why the server ended the connection.
    ended: Option<String>,
    /// Message bytes the server got.
    received: usize,
    to_server: Vec<Vec<u8>>,
    wake: Instant,
}

impl Pair {
    /// A client that opens `channels` data channels.
    fn new(channels: usize) -> Self {
        let now = hybrid_platform::time::now();
        let client_addr: SocketAddr = "127.0.0.1:40004".parse().expect("addr");
        let server_addr: SocketAddr = "127.0.0.1:40005".parse().expect("addr");
        let mut client = Rtc::builder()
            .set_sctp_max_message_size(MAX_MESSAGE)
            .set_sctp_max_buffered_amount(1 << 20)
            .build(now);
        client.add_local_candidate(Candidate::host(client_addr, "udp").expect("candidate"));
        let mut api = client.sdp_api();
        for i in 0..channels {
            let _ = api.add_channel(match i {
                0 => RELIABLE.into(),
                1 => UNRELIABLE.into(),
                _ => format!("channel {i}"),
            });
        }
        let (offer, pending) = api.apply().expect("offer");
        let sdp = offer.to_sdp_string();
        let parsed = parse_offer(&sdp).expect("offer parses");
        let key = <p384::SecretKey as p384::elliptic_curve::Generate>::generate();
        let (conn, answer) =
            connect(&parsed, server_addr, None, 1 << 20, &key, now).expect("connect");
        let answer = str0m::change::SdpAnswer::from_sdp_string(&answer).expect("answer parses");
        client
            .sdp_api()
            .accept_answer(pending, answer)
            .expect("answer accepted");
        Self {
            client,
            conn,
            client_addr,
            server_addr,
            now,
            ended: None,
            received: 0,
            to_server: Vec::new(),
            wake: now,
        }
    }

    /// Five milliseconds: everything sent by one side reaches the other.
    fn step(&mut self) {
        let mut got = Vec::new();
        self.wake = drain_client(&mut self.client, &mut self.to_server, &mut got);
        for d in std::mem::take(&mut self.to_server) {
            match self.conn.receive(self.client_addr, &d, self.now) {
                Ok(r) => self.received += r.game.iter().map(Vec::len).sum::<usize>(),
                Err(e) => self.ended = Some(e),
            }
        }
        let mut to_client: Vec<Vec<u8>> = Vec::new();
        self.conn.flush(self.now, |_, d| to_client.push(d.to_vec()));
        if let Some(why) = self.conn.closed() {
            self.ended = Some(why.to_owned());
        }
        for d in to_client {
            let input = Input::Receive(
                self.now,
                Receive {
                    proto: Protocol::Udp,
                    source: self.server_addr,
                    destination: self.client_addr,
                    contents: d.as_slice().try_into().expect("datagram"),
                },
            );
            self.client.handle_input(input).expect("client receive");
            self.wake = drain_client(&mut self.client, &mut self.to_server, &mut got);
        }
        self.now += Duration::from_millis(5);
        if self.now >= self.wake {
            self.client
                .handle_input(Input::Timeout(self.now))
                .expect("client timeout");
        }
    }
}

/// The two channels of a client open; a connection with many more is ended.
#[test]
fn a_connection_has_few_channels() {
    let mut usual = Pair::new(2);
    let mut many = Pair::new(200);
    for _ in 0..600 {
        usual.step();
        if many.ended.is_none() {
            many.step();
        }
    }
    assert!(usual.conn.reliable.is_some());
    assert_eq!(usual.ended, None);
    assert!(many.ended.is_some(), "200 channels are open");
}

/// A client that sends much for long stays connected: finished messages are not held.
#[test]
fn a_long_upload_stays_connected() {
    let mut pair = Pair::new(2);
    let id = loop {
        pair.step();
        assert_eq!(pair.ended, None);
        if pair.conn.reliable.is_some()
            && let Some(id) = pair.client.direct_api().channel_id_by_sctp_stream_id(0)
        {
            break id;
        }
    };
    pair.conn.logged_in();
    let mut message = vec![7; 30_000];
    message[0] = 0;
    let mut sent = 0;
    while pair.received < 20 << 20 {
        while sent < 24 << 20
            && let Some(mut c) = pair.client.channel(id)
            && c.write(true, &message).is_ok_and(|taken| taken)
        {
            sent += message.len();
        }
        pair.step();
        assert_eq!(pair.ended, None, "after {} bytes", pair.received);
        assert!(pair.now < hybrid_platform::time::now() + Duration::from_secs(600));
    }
}

/// The packets a client sends right before it closes the channel (its `packet_violation_warning`
/// when it rejects a packet) are still handed out; the close follows (#280: the complaint was
/// dropped, so the log never named the rejected packet).
#[test]
fn packets_that_arrive_with_the_close_are_handed_out() {
    let start = hybrid_platform::time::now();
    let client_addr: SocketAddr = "127.0.0.1:40002".parse().expect("addr");
    let server_addr: SocketAddr = "127.0.0.1:40003".parse().expect("addr");
    let mut client = Rtc::builder().build(start);
    client.add_local_candidate(Candidate::host(client_addr, "udp").expect("candidate"));
    let mut api = client.sdp_api();
    let _ = api.add_channel(RELIABLE.into());
    let (offer, _pending) = api.apply().expect("offer");
    let sdp = offer.to_sdp_string();
    let parsed = parse_offer(&sdp).expect("offer parses");
    let key = <p384::SecretKey as p384::elliptic_curve::Generate>::generate();
    let (mut conn, _) = connect(&parsed, server_addr, None, 1 << 20, &key, start).expect("connect");
    conn.game.push(vec![156, 1, 2]);
    conn.closed = Some("the client closed the connection".into());
    let got = conn
        .receive(client_addr, &[], start)
        .expect("the last packets come first");
    assert_eq!(got.game, vec![vec![156, 1, 2]]);
    assert!(conn.receive(client_addr, &[], start).is_err());
    assert!(conn.closed().is_some());
}

/// A binding request with USERNAME `abc:xyz` and MESSAGE-INTEGRITY keyed with `key`.
fn binding_request(key: &[u8]) -> Vec<u8> {
    use hmac::{KeyInit, Mac};
    let mut d = vec![0, 1, 0, 36, 0x21, 0x12, 0xa4, 0x42];
    d.extend([0u8; 12]);
    d.extend([0, 6, 0, 7]);
    d.extend(b"abc:xyz\0");
    let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(key).unwrap();
    mac.update(&d);
    d.extend([0, 8, 0, 20]);
    d.extend(mac.finalize().into_bytes());
    d
}

#[test]
fn stun_username_and_integrity() {
    let d = binding_request(b"secret");
    let (ufrag, at) = stun_request(&d).unwrap();
    assert_eq!(ufrag, "abc");
    assert!(stun_integrity_ok(&d, at, b"secret"));
    assert!(!stun_integrity_ok(&d, at, b"other"));
    // Without the attribute nothing routes.
    assert_eq!(stun_request(d.get(..32).unwrap()), None);
}

#[test]
fn stun_routes_few_addresses_and_only_with_integrity() {
    let (closed, _rx) = mpsc::unbounded_channel();
    let hub = Hub::new(None, closed);
    let (tx, _inbox) = mpsc::channel(1);
    hub.sessions.lock().unwrap().insert(
        "abc".into(),
        Route {
            inbox: tx,
            pwd: "secret".into(),
            addresses: 0,
        },
    );
    assert!(hub.route(&binding_request(b"guess")).is_none());
    let good = binding_request(b"secret");
    for _ in 0..MAX_ADDRESSES {
        assert!(hub.route(&good).is_some());
    }
    assert!(hub.route(&good).is_none());
}

#[test]
fn a_name_players_use_stays_known() {
    let now = hybrid_platform::time::now();
    let name = || Name {
        address: Some(SocketAddr::from(([203, 0, 113, 1], 19132))),
        at: now,
        used: Arc::default(),
    };
    let mut names = FxHashMap::default();
    let own = name();
    remember(&mut names, "own:19132".into(), own.clone(), now);
    own.used.store(true, Ordering::Relaxed);
    let later = now + LOOKUP_TTL * 2;
    for i in 0..MAX_LOOKUPS_KEPT * 2 {
        let other = Name {
            at: later,
            ..name()
        };
        remember(&mut names, format!("n{i}:19132"), other, later);
    }
    assert_eq!(names.len(), MAX_LOOKUPS_KEPT);
    assert!(names.contains_key("own:19132"));
}

/// Offers through LAN discovery, whose address nothing proves, have few places of their own
/// and leave them soon.
#[test]
fn discovery_offers_take_no_login_places() {
    let shared = crate::session::tests::shared();
    let mut client = Rtc::builder().build(hybrid_platform::time::now());
    let mut api = client.sdp_api();
    let _ = api.add_channel(RELIABLE.into());
    let sdp = api.apply().expect("offer").0.to_sdp_string();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let any = SocketAddr::from(([127, 0, 0, 1], 0));
            let socket = Arc::new(hybrid_platform::net::bind_udp(any).await.unwrap());
            let candidate = socket.local_addr().unwrap();
            let (closed, _rx) = mpsc::unbounded_channel();
            let hub = Arc::new(Hub::new(None, closed));
            let opened = (0..40u8)
                .filter(|i| {
                    let from = SocketAddr::from(([10, 0, *i, 1], 1000));
                    let signal = Signal::Discovery { private: true };
                    open(&sdp, from, candidate, signal, &shared, &hub, &socket).is_ok()
                })
                .count();
            assert_eq!(opened, 16);
            let ip = |i: u8| IpAddr::from([10, 1, i, 1]);
            let logins: Vec<_> = (0..64)
                .filter_map(|i| shared.pending.admit(ip(i)))
                .collect();
            assert_eq!(logins.len(), 64);
        });
}

#[test]
fn an_offer_waits_shortly_for_its_client() {
    let start = hybrid_platform::time::now();
    let mut conn = connection(None);
    conn.awaited = true;
    let mut s = crate::session::tests::session();
    s.link = crate::session::Link::Net(Box::new(conn));
    s.tick(start + Duration::from_secs(2));
    assert!(!s.done);
    s.tick(start + Duration::from_secs(5));
    assert!(s.done);
}

#[test]
fn host_names_are_checked() {
    assert!(is_dns_name("play.example.com"));
    assert!(is_dns_name("localhost"));
    for bad in ["", "a..b", "-a.com", "a_b.com", "a b", &"a".repeat(64)] {
        assert!(!is_dns_name(bad), "{bad:?}");
    }
}
