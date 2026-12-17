//! Sockets: the game port, RCON, Query, the tunnel, Bedrock, voice.
//!
//! The socket types are tokio's, served by the network runtime, and std's in [`blocking`] (handed
//! across processes or served by a thread of their own). The core opens sockets only through the
//! functions here ([`listen`], [`connect`], [`bind_udp`], [`lookup`], [`blocking::bind_udp`]),
//! never through the types' own `bind` or `connect`: a target that opens sockets differently
//! (WASI preview 1: the listener the host opened; the browser: a stream to the relay) brings its
//! own way, and what a target cannot do fails with [`io::ErrorKind::Unsupported`]. The types'
//! other methods (accept, read, write, split) are the same on every target.

use std::future::Future;
use std::io;
use std::net::SocketAddr;

pub use crate::backend::net::{TcpListener, TcpStream, UdpSocket, tcp};

use crate::Current;

/// The sockets of a backend.
pub trait Network {
    /// Whether the target has UDP sockets (Bedrock, Query and voice need them).
    const UDP: bool;
    /// A listening TCP socket on `addr`.
    fn listen(addr: SocketAddr) -> impl Future<Output = io::Result<TcpListener>> + Send;
    /// A TCP connection to `addr`.
    fn connect(addr: SocketAddr) -> impl Future<Output = io::Result<TcpStream>> + Send;
    /// A UDP socket on `addr`.
    fn bind_udp(addr: SocketAddr) -> impl Future<Output = io::Result<UdpSocket>> + Send;
    /// The addresses of `host` (`name:port`).
    fn lookup(host: &str) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + Send;
    /// A blocking UDP socket on `addr`.
    fn bind_udp_blocking(addr: SocketAddr) -> io::Result<blocking::UdpSocket>;
    /// Limits the bytes the system keeps unsent for `stream` before its writer waits, where the
    /// target can.
    fn limit_unsent(stream: &TcpStream, bytes: u32) -> io::Result<()>;
    /// A second handle of the listening socket `listener` (it keeps listening when the first is
    /// closed).
    fn duplicate_listener(listener: &TcpListener) -> io::Result<blocking::TcpListener>;
    /// A second handle of the UDP socket `socket`.
    fn duplicate_udp(socket: &UdpSocket) -> io::Result<blocking::UdpSocket>;
}

/// Whether the target has UDP sockets: without them, Bedrock, Query and voice stay off.
pub const UDP: bool = <Current as Network>::UDP;

/// A listening TCP socket on `addr`.
pub fn listen(addr: SocketAddr) -> impl Future<Output = io::Result<TcpListener>> + Send {
    <Current as Network>::listen(addr)
}

/// A TCP connection to `addr`.
pub fn connect(addr: SocketAddr) -> impl Future<Output = io::Result<TcpStream>> + Send {
    <Current as Network>::connect(addr)
}

/// A UDP socket on `addr`.
pub fn bind_udp(addr: SocketAddr) -> impl Future<Output = io::Result<UdpSocket>> + Send {
    <Current as Network>::bind_udp(addr)
}

/// The addresses of `host` (`name:port`, or an address with port).
pub fn lookup(host: &str) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + Send {
    <Current as Network>::lookup(host)
}

/// Limits the bytes the system keeps unsent for `stream` before its writer waits
/// (`TCP_NOTSENT_LOWAT` on Linux): a slow link then shows as a waiting writer instead of
/// seconds of data queued in the system. Does nothing where the target has no such limit.
pub fn limit_unsent(stream: &TcpStream, bytes: u32) -> io::Result<()> {
    <Current as Network>::limit_unsent(stream, bytes)
}

/// A second handle of the listening socket `listener`: it keeps listening when the first is
/// closed (a restart hands it to the next process).
pub fn duplicate_listener(listener: &TcpListener) -> io::Result<blocking::TcpListener> {
    <Current as Network>::duplicate_listener(listener)
}

/// A second handle of the UDP socket `socket`.
pub fn duplicate_udp(socket: &UdpSocket) -> io::Result<blocking::UdpSocket> {
    <Current as Network>::duplicate_udp(socket)
}

/// Blocking sockets (std's): handed across processes, or served by a thread of their own.
pub mod blocking {
    use std::io;
    use std::net::SocketAddr;

    pub use std::net::{TcpListener, TcpStream, UdpSocket};

    use super::Network as _;
    use crate::Current;

    /// A blocking UDP socket on `addr`.
    pub fn bind_udp(addr: SocketAddr) -> io::Result<UdpSocket> {
        Current::bind_udp_blocking(addr)
    }
}
