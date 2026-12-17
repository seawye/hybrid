use std::future::{Future, Ready, poll_fn, ready};
use std::io;
use std::net::SocketAddr;
use std::os::fd::{FromRawFd as _, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;

pub use tokio::net::{TcpListener, TcpStream, tcp};

use super::Wasi;
use crate::net::{Network, blocking};

/// The descriptor of the listening socket the host opened before the start (wasmtime's
/// `--tcplisten`: the first after standard input, output and error); `HYBRID_LISTEN_FD`
/// names another.
const LISTEN_FD: RawFd = 3;

/// Whether the host's listening socket was taken: there is only one.
static LISTENER_TAKEN: AtomicBool = AtomicBool::new(false);

/// WASI preview 1 has no UDP: no value of this type exists, [`Network::bind_udp`] fails.
#[derive(Debug)]
pub enum UdpSocket {}

/// The methods of tokio's socket the core uses; never called: there is no socket.
impl UdpSocket {
    /// Fails: a socket of another process cannot arrive here.
    pub fn from_std(_socket: blocking::UdpSocket) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// The local address.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        match *self {}
    }

    /// Receives a datagram into `buf`: its length and sender.
    pub fn recv_from(&self, _buf: &mut [u8]) -> Ready<io::Result<(usize, SocketAddr)>> {
        match *self {}
    }

    /// Sends `buf` to `target`.
    pub fn send_to(&self, _buf: &[u8], _target: SocketAddr) -> Ready<io::Result<usize>> {
        match *self {}
    }

    /// Sends `buf` to `target` if the socket can take it now.
    pub fn try_send_to(&self, _buf: &[u8], _target: SocketAddr) -> io::Result<usize> {
        match *self {}
    }
}

impl Network for Wasi {
    const UDP: bool = false;

    /// Lazy like an `async fn` (`poll_fn`, not `ready`): tokio takes the socket only inside its
    /// runtime, where the future is polled.
    fn listen(_addr: SocketAddr) -> impl Future<Output = io::Result<TcpListener>> + Send {
        poll_fn(|_| Poll::Ready(take_listener()))
    }

    #[cfg(not(feature = "browser"))]
    fn connect(_addr: SocketAddr) -> impl Future<Output = io::Result<TcpStream>> + Send {
        ready(Err(io::ErrorKind::Unsupported.into()))
    }

    /// Blocks the runtime thread until the host opened the stream (a WebSocket): connections
    /// are rare there (the tunnel and its player streams).
    #[cfg(feature = "browser")]
    fn connect(addr: SocketAddr) -> impl Future<Output = io::Result<TcpStream>> + Send {
        poll_fn(move |_| Poll::Ready(super::browser::connect(addr)))
    }

    fn bind_udp(_addr: SocketAddr) -> impl Future<Output = io::Result<UdpSocket>> + Send {
        ready(Err(io::ErrorKind::Unsupported.into()))
    }

    #[cfg(not(feature = "browser"))]
    fn lookup(_host: &str) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + Send {
        ready(Err(io::ErrorKind::Unsupported.into()))
    }

    #[cfg(feature = "browser")]
    fn lookup(host: &str) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + Send {
        let host = host.to_owned();
        poll_fn(move |_| Poll::Ready(super::browser::lookup(&host)))
    }

    fn bind_udp_blocking(_addr: SocketAddr) -> io::Result<blocking::UdpSocket> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn limit_unsent(_stream: &TcpStream, _bytes: u32) -> io::Result<()> {
        Ok(())
    }

    fn duplicate_listener(_listener: &TcpListener) -> io::Result<blocking::TcpListener> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn duplicate_udp(socket: &UdpSocket) -> io::Result<blocking::UdpSocket> {
        match *socket {}
    }
}

/// Takes the host's listening socket (there is one).
fn take_listener() -> io::Result<TcpListener> {
    if LISTENER_TAKEN.swap(true, Ordering::AcqRel) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the host opened one listening socket, which is taken",
        ));
    }
    let fd = std::env::var("HYBRID_LISTEN_FD")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(LISTEN_FD);
    // SAFETY: the descriptor is the host's listening socket, taken once (above); it is not
    // used anywhere else. Checked to be a socket right after.
    let listener = unsafe { blocking::TcpListener::from_raw_fd(fd) };
    if !is_socket(&listener) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("the host opened no listening socket (descriptor {fd})"),
        ));
    }
    listener.set_nonblocking(true)?;
    TcpListener::from_std(listener)
}

/// Whether `listener`'s descriptor is a socket (WASI preview 1 tells no socket addresses).
fn is_socket(listener: &blocking::TcpListener) -> bool {
    use std::os::fd::AsRawFd as _;
    // SAFETY: an all-zero `stat` is a valid value to be overwritten, the descriptor is open for
    // the call and `stat` is writable.
    let (found, stat) = unsafe {
        let mut stat: libc::stat = std::mem::zeroed();
        (libc::fstat(listener.as_raw_fd(), &raw mut stat) == 0, stat)
    };
    found && stat.st_mode & libc::S_IFMT == libc::S_IFSOCK
}
