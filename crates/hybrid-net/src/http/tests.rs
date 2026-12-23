use std::io::{Read, Write};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;

use super::{HttpError, HttpEvent, HttpHandlers, HttpPlugins, HttpTaker, MAX_BUFFERED};
use crate::{ConfigurationData, HttpSender, NetConfig, Network, StatusInfo};

const PLUGIN: u32 = 3;
const HEAD: &[u8] = b"GET /pack.zip HTTP/1.1\r\nHost: localhost\r\n\r\n";
/// A handshake for the status and the status request.
const STATUS: &[u8] = &[7, 0, 1, 1, b'a', 0x63, 0xdd, 1, 1, 0];
const ANSWER: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";

/// A handler that takes or declines every request, answering it while it is asked.
#[derive(Default)]
struct Recorder {
    take: bool,
    answer: bool,
    close: bool,
    plugins: OnceLock<Weak<HttpPlugins>>,
    seen: Mutex<Vec<(String, Vec<u8>)>>,
}

impl Recorder {
    fn seen(&self) -> Vec<(String, Vec<u8>)> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn note(&self, what: &str, data: &[u8]) {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((what.to_owned(), data.to_vec()));
    }
}

impl HttpHandlers for Recorder {
    fn request(
        &self,
        connection: u64,
        _address: SocketAddr,
        head: &[u8],
        ask: &mut dyn FnMut(u32),
    ) -> Option<HttpTaker> {
        ask(PLUGIN);
        self.note("Request", head);
        let plugins = self.plugins.get().and_then(Weak::upgrade).expect("plugins");
        if self.answer {
            assert_eq!(plugins.write(PLUGIN, connection, ANSWER), Ok(()));
        }
        if self.close {
            assert_eq!(plugins.close(PLUGIN, connection), Ok(()));
        }
        self.take.then_some(HttpTaker {
            plugin: PLUGIN,
            handler: 1,
        })
    }

    fn event(
        &self,
        _taker: HttpTaker,
        event: HttpEvent,
        _connection: u64,
        _address: SocketAddr,
        data: &[u8],
    ) {
        self.note(&format!("{event:?}"), data);
    }
}

fn start(
    recorder: &Arc<Recorder>,
    wanted: bool,
    nethernet: Option<HttpSender>,
) -> (Network, Arc<HttpPlugins>) {
    let plugins = Arc::new(HttpPlugins::default());
    let network = start_with(recorder, &plugins, nethernet, 1024);
    plugins.set_wanted(wanted);
    (network, plugins)
}

/// Starts a network of `max` Java connections with `plugins`, which look for HTTP requests.
fn start_with(
    recorder: &Arc<Recorder>,
    plugins: &Arc<HttpPlugins>,
    nethernet: Option<HttpSender>,
    max: usize,
) -> Network {
    let _ = recorder.plugins.set(Arc::downgrade(plugins));
    plugins.install(Arc::<Recorder>::clone(recorder));
    plugins.set_wanted(true);
    let config = NetConfig {
        bind: ([127, 0, 0, 1], 0).into(),
        http: nethernet,
        http_plugins: Some(Arc::clone(plugins)),
        max_connections: max,
        status_timeout: Duration::from_millis(500),
        ..NetConfig::default()
    };
    let tags = hybrid_protocol::packets::configuration::clientbound::UpdateTags {
        registries: Vec::new(),
    };
    let configuration = ConfigurationData::new(Vec::new(), Vec::new(), &[], &[], &tags);
    let (network, _arrivals) =
        Network::start(config, &StatusInfo::default(), configuration, None).expect("start");
    network
}

/// Connects, sends `bytes` and reads until the server closes.
fn exchange(network: &Network, bytes: &[u8]) -> Vec<u8> {
    let mut client = std::net::TcpStream::connect(network.local_addr()).expect("connect");
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    client.write_all(bytes).expect("send");
    let mut got = Vec::new();
    let _ = client.read_to_end(&mut got);
    got
}

/// Without a handler the game port does not look for HTTP: a request is read as Minecraft
/// (and closed by its decoder) and no handler hears of it; the server list still answers.
#[test]
fn without_a_handler_http_is_read_as_minecraft() {
    let recorder = Arc::new(Recorder {
        take: true,
        ..Recorder::default()
    });
    let (network, _plugins) = start(&recorder, false, None);
    assert_eq!(exchange(&network, HEAD), b"");
    // A status request is answered.
    let mut client = std::net::TcpStream::connect(network.local_addr()).expect("connect");
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    client.write_all(STATUS).expect("send");
    let mut status = [0u8; 256];
    let n = client.read(&mut status).expect("status");
    assert!(
        status
            .get(..n)
            .is_some_and(|s| s.windows(9).any(|w| w == b"\"version\"")),
        "{:?}",
        status.get(..n)
    );
    assert_eq!(recorder.seen().len(), 0);
    network.shutdown();
}

/// A handler takes a request and answers it while it is asked; bytes that came with the head
/// are its first data.
#[test]
fn a_taken_request_is_answered() {
    let recorder = Arc::new(Recorder {
        take: true,
        answer: true,
        close: true,
        ..Recorder::default()
    });
    let (network, plugins) = start(&recorder, true, None);
    let sent = [HEAD, b"body"].concat();
    assert_eq!(exchange(&network, &sent), ANSWER);
    let seen = wait_for(&recorder, 3);
    assert_eq!(
        seen,
        [
            ("Request".to_owned(), HEAD.to_vec()),
            ("Data".to_owned(), b"body".to_vec()),
            ("Closed".to_owned(), Vec::new()),
        ]
    );
    assert_eq!(plugins.open(), 0);
    network.shutdown();
}

/// A declined request goes to `NetherNet` with what was read; what the handler wrote while it
/// was asked is dropped.
#[test]
fn a_declined_request_goes_to_nethernet_with_its_head() {
    let recorder = Arc::new(Recorder {
        answer: true,
        ..Recorder::default()
    });
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    let (network, plugins) = start(&recorder, true, Some(tx));
    let mut client = std::net::TcpStream::connect(network.local_addr()).expect("connect");
    client.write_all(HEAD).expect("send");
    let (handed, _, read) = rx.blocking_recv().expect("handed over");
    assert_eq!(read, HEAD);
    drop(handed);
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let mut got = Vec::new();
    let _ = client.read_to_end(&mut got);
    assert_eq!(got, b"", "{got:?}");
    assert_eq!(recorder.seen().len(), 1);
    assert_eq!(plugins.open(), 0);
    network.shutdown();
}

/// Without `NetherNet` a declined request is closed, as Minecraft's decoder closes it.
#[test]
fn a_declined_request_is_closed() {
    let recorder = Arc::new(Recorder {
        answer: true,
        ..Recorder::default()
    });
    let (network, _plugins) = start(&recorder, true, None);
    assert_eq!(exchange(&network, HEAD), b"");
    assert_eq!(recorder.seen().len(), 1);
    network.shutdown();
}

/// A head over the limit is answered with 431 before any handler sees it.
#[test]
fn a_long_head_is_refused() {
    let recorder = Arc::new(Recorder {
        take: true,
        ..Recorder::default()
    });
    let (network, _plugins) = start(&recorder, true, None);
    let mut long = b"GET /".to_vec();
    long.resize(super::MAX_HEAD + 100, b'a');
    let got = exchange(&network, &long);
    assert!(got.starts_with(b"HTTP/1.1 431 "), "{got:?}");
    assert_eq!(recorder.seen().len(), 0);
    network.shutdown();
}

/// A head that does not end within the handshake timeout is closed without a handler.
#[test]
fn a_slow_head_is_closed() {
    let recorder = Arc::new(Recorder {
        take: true,
        ..Recorder::default()
    });
    let (network, _plugins) = start(&recorder, true, None);
    let started = std::time::Instant::now();
    assert_eq!(exchange(&network, b"GET / HTTP/1.1\r\n"), b"");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(recorder.seen().len(), 0);
    network.shutdown();
}

/// Unloading a plugin closes its connections without further events.
#[test]
fn unloading_the_plugin_closes_its_connections() {
    let recorder = Arc::new(Recorder {
        take: true,
        ..Recorder::default()
    });
    let (network, plugins) = start(&recorder, true, None);
    let mut client = std::net::TcpStream::connect(network.local_addr()).expect("connect");
    client.write_all(HEAD).expect("send");
    wait_for(&recorder, 1);
    let connection = (0..64)
        .find(|c| plugins.write(PLUGIN, *c, b"").is_ok())
        .expect("taken connection");
    assert_eq!(
        plugins.write(PLUGIN + 1, connection, b"x"),
        Err(HttpError::NotFound)
    );
    assert_eq!(
        plugins.write(PLUGIN, connection, &vec![0; MAX_BUFFERED + 1]),
        Err(HttpError::TooLong)
    );
    plugins.drop_plugin(PLUGIN);
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let mut got = Vec::new();
    let _ = client.read_to_end(&mut got);
    assert_eq!(got, b"");
    for _ in 0..200 {
        if plugins.open() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(plugins.open(), 0);
    assert_eq!(recorder.seen().len(), 1, "no event after the unload");
    network.shutdown();
}

/// Taken connections leave the Java connections' limits and have a pool of their own.
#[test]
fn taken_connections_leave_room_for_players() {
    let recorder = Arc::new(Recorder {
        take: true,
        ..Recorder::default()
    });
    let plugins = Arc::new(HttpPlugins::with_room(3));
    let network = start_with(&recorder, &plugins, None, 2);
    let mut held = Vec::new();
    for n in 1..=3 {
        let mut client = std::net::TcpStream::connect(network.local_addr()).expect("connect");
        client.write_all(HEAD).expect("send");
        assert_eq!(wait_for(&recorder, n).len(), n);
        held.push(client);
    }
    // One more finds the pool full; a player still gets in.
    assert_eq!(exchange(&network, HEAD), b"");
    assert_eq!(recorder.seen().len(), 3);
    let mut client = std::net::TcpStream::connect(network.local_addr()).expect("connect");
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    client.write_all(STATUS).expect("send");
    assert!(client.read(&mut [0u8; 256]).expect("status") > 0);
    network.shutdown();
}

/// A connection that sends nothing, or only the first byte of a request, is closed at the
/// handshake timeout, not at twice that.
#[test]
fn a_silent_connection_has_one_deadline() {
    let recorder = Arc::new(Recorder::default());
    let (network, _plugins) = start(&recorder, true, None);
    for bytes in [&b""[..], b"G"] {
        let started = std::time::Instant::now();
        assert_eq!(exchange(&network, bytes), b"");
        let took = started.elapsed();
        assert!(took < Duration::from_millis(950), "{took:?}");
    }
    network.shutdown();
}

/// A client that takes an answer only byte by byte is closed.
#[tokio::test]
async fn a_client_that_hardly_reads_is_closed() {
    use tokio::io::AsyncReadExt;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let connected = tokio::net::TcpStream::connect(address)
        .await
        .expect("connect");
    let (server, _) = listener.accept().await.expect("accept");
    let idle = Duration::from_millis(300);
    let conn = super::HttpConn::new();
    conn.out().queue.push_back(vec![0; MAX_BUFFERED * 8]);
    let reader = async {
        let (mut client, mut byte) = (connected, [0u8; 1]);
        loop {
            tokio::time::sleep(idle / 4).await;
            if client.read(&mut byte).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        dropped = super::run(&conn, server, b"", idle, &|_, _| {}) => assert!(!dropped),
        () = reader => panic!("the reader ends only with the connection"),
        () = tokio::time::sleep(Duration::from_secs(10)) => panic!("the connection stays open"),
    }
}

/// The events seen once there are `n`.
fn wait_for(recorder: &Recorder, n: usize) -> Vec<(String, Vec<u8>)> {
    for _ in 0..400 {
        let seen = recorder.seen();
        if seen.len() >= n {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    recorder.seen()
}
