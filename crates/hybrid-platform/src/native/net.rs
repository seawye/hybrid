use std::io;
use std::net::SocketAddr;

pub use tokio::net::{TcpListener, TcpStream, UdpSocket, tcp};

use super::Native;
use crate::net::{Network, blocking};

impl Network for Native {
    const UDP: bool = true;

    async fn listen(addr: SocketAddr) -> io::Result<TcpListener> {
        TcpListener::bind(addr).await
    }

    async fn connect(addr: SocketAddr) -> io::Result<TcpStream> {
        TcpStream::connect(addr).await
    }

    async fn bind_udp(addr: SocketAddr) -> io::Result<UdpSocket> {
        UdpSocket::bind(addr).await
    }

    async fn lookup(host: &str) -> io::Result<Vec<SocketAddr>> {
        Ok(tokio::net::lookup_host(host).await?.collect())
    }

    fn bind_udp_blocking(addr: SocketAddr) -> io::Result<blocking::UdpSocket> {
        blocking::UdpSocket::bind(addr)
    }

    #[cfg(target_os = "linux")]
    fn limit_unsent(stream: &TcpStream, bytes: u32) -> io::Result<()> {
        socket2::SockRef::from(stream).set_tcp_notsent_lowat(bytes)
    }

    #[cfg(not(target_os = "linux"))]
    fn limit_unsent(_stream: &TcpStream, _bytes: u32) -> io::Result<()> {
        Ok(())
    }

    #[cfg(unix)]
    fn duplicate_listener(listener: &TcpListener) -> io::Result<blocking::TcpListener> {
        use std::os::fd::AsFd as _;
        Ok(listener.as_fd().try_clone_to_owned()?.into())
    }

    #[cfg(windows)]
    fn duplicate_listener(listener: &TcpListener) -> io::Result<blocking::TcpListener> {
        use std::os::windows::io::AsSocket as _;
        Ok(listener.as_socket().try_clone_to_owned()?.into())
    }

    #[cfg(unix)]
    fn duplicate_udp(socket: &UdpSocket) -> io::Result<blocking::UdpSocket> {
        use std::os::fd::AsFd as _;
        Ok(socket.as_fd().try_clone_to_owned()?.into())
    }

    #[cfg(windows)]
    fn duplicate_udp(socket: &UdpSocket) -> io::Result<blocking::UdpSocket> {
        use std::os::windows::io::AsSocket as _;
        Ok(socket.as_socket().try_clone_to_owned()?.into())
    }
}
