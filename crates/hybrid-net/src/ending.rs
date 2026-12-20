//! The players' connections that have not finished ending: [`crate::Network::shutdown`] waits
//! for them, so a player kicked just before the stop reads the disconnect message and a clean
//! end of the stream instead of a reset (#601).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::Notify;

/// Counts the connections that entered play and have not ended: the connection itself, then
/// its writer writing the queued packets (the disconnect message last) and the drain of what
/// the client still sends ([`crate::outbound::drain`]).
#[derive(Debug, Default)]
pub(crate) struct Ending {
    count: AtomicUsize,
    idle: Notify,
}

impl Ending {
    /// One connection more until the returned guard drops.
    pub(crate) fn enter(self: &Arc<Self>) -> Guard {
        self.count.fetch_add(1, Ordering::AcqRel);
        Guard(Arc::clone(self))
    }

    /// Returns once no connection is ending.
    pub(crate) async fn idle(&self) {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.count.load(Ordering::Acquire) == 0 {
                return;
            }
            notified.await;
        }
    }
}

/// A connection counted in [`Ending`].
#[derive(Debug)]
pub(crate) struct Guard(Arc<Ending>);

impl Drop for Guard {
    fn drop(&mut self) {
        if self.0.count.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "a test may unwrap what it built"
    )]

    use hybrid_protocol::client::{ClientError, TestClient};
    use hybrid_protocol::packets::handshake::Intent;
    use hybrid_protocol::packets::play::{clientbound, serverbound};
    use hybrid_protocol::sets::ClientboundPlay;
    use hybrid_protocol::text::Component;
    use std::io::Read;
    use std::time::Duration;

    /// A player kicked right before the network stops, while it still sends: the client reads
    /// the disconnect message and the end of the stream, not a reset.
    #[test]
    fn a_player_kicked_before_the_stop_reads_the_disconnect_and_a_clean_end() {
        let config = crate::NetConfig {
            bind: ([127, 0, 0, 1], 0).into(),
            online_mode: false,
            ..crate::NetConfig::default()
        };
        let tags = hybrid_protocol::packets::configuration::clientbound::UpdateTags {
            registries: Vec::new(),
        };
        let configuration = crate::ConfigurationData::new(Vec::new(), Vec::new(), &[], &[], &tags);
        let (network, arrivals) =
            crate::Network::start(config, &crate::StatusInfo::default(), configuration, None)
                .expect("start");
        let addr = network.local_addr();
        let world = hybrid_platform::thread::named("world".into())
            .spawn(move || {
                arrivals.logins.recv().expect("login").admit(false);
                arrivals.joins.recv().expect("join")
            })
            .expect("world thread");
        let mut client = TestClient::new(std::net::TcpStream::connect(addr).expect("connect"));
        client
            .handshake("localhost", addr.port(), Intent::Login)
            .unwrap();
        client.login("Kicked", None).unwrap();
        client.configure().unwrap();
        let joined = world.join().expect("world");
        joined.outbound.send(&clientbound::Disconnect {
            reason: Component::text("Server closed"),
        });
        joined.outbound.close();
        let client = hybrid_platform::thread::named("client".into())
            .spawn(move || {
                client
                    .stream_mut()
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut kicked = false;
                while !kicked {
                    match client.recv_raw() {
                        Ok(body) => {
                            kicked = matches!(
                                ClientboundPlay::decode(&body),
                                Ok(ClientboundPlay::Disconnect(_))
                            );
                        }
                        Err(ClientError::Io(e)) => return Err(e.kind()),
                        Err(e) => panic!("{e:?}"),
                    }
                }
                let mut buf = [0u8; 4096];
                loop {
                    match client.stream_mut().read(&mut buf) {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(e) => return Err(e.kind()),
                    }
                }
                // A client still sends until it handles the disconnect: a closed socket
                // answers with a reset, the second write fails.
                std::thread::sleep(Duration::from_millis(100));
                for _ in 0..2 {
                    for _ in 0..100 {
                        client
                            .send(&serverbound::ClientTickEnd)
                            .map_err(|_| std::io::ErrorKind::ConnectionReset)?;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Ok(())
            })
            .expect("client thread");
        network.shutdown();
        assert_eq!(client.join().expect("client"), Ok(()));
    }
}
