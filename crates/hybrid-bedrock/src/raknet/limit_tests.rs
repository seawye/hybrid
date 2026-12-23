//! What one peer can make the server hold and send again.

use super::*;

const MTU: u16 = 1492;

fn conn() -> (RakConn, Instant) {
    let now = hybrid_platform::time::now();
    let peer = SocketAddr::from(([127, 0, 0, 1], 1));
    (RakConn::new(peer, MTU, Limits::default(), now), now)
}

fn flush(c: &mut RakConn, now: Instant) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    c.flush(now, |d| out.push(d.to_vec()));
    out
}

fn bytes(datagrams: &[Vec<u8>]) -> usize {
    datagrams.iter().map(Vec::len).sum()
}

/// A NAK or ACK datagram of one range.
fn report(flag: u8, first: u32, last: u32) -> Vec<u8> {
    let mut d = vec![FLAG_VALID | flag, 0, 1, 0];
    write_u24(&mut d, first);
    write_u24(&mut d, last);
    d
}

/// Loss reports for everything in flight, again and again, cost a fixed amount.
#[test]
fn repeated_loss_reports_send_a_fixed_amount() {
    for (logged_in, limit) in [(false, 256 << 10), (true, 4 << 20)] {
        let (mut c, now) = conn();
        if logged_in {
            c.logged_in();
        }
        c.send_game(&vec![7; 1 << 20]);
        let first = bytes(&flush(&mut c, now));
        assert!(first > 1 << 20);
        let mut again = 0;
        for _ in 0..200 {
            let last = c.next_datagram.wrapping_sub(1);
            let from = last.saturating_sub(4000);
            c.receive(&report(FLAG_NAK, from, last), now).unwrap();
            again += bytes(&flush(&mut c, now));
        }
        assert!(again <= limit, "logged in {logged_in}: {again} bytes again");
    }
}

/// A peer that confirms one datagram now and then and never the rest is given up.
#[test]
fn data_that_is_never_confirmed_ends_the_connection() {
    let (mut c, start) = conn();
    c.logged_in();
    // Each message fills a datagram.
    c.send_game(&[1; 1200]);
    let mut now = start;
    for _ in 0..600 {
        now += Duration::from_millis(100);
        c.send_game(&[2; 1200]);
        flush(&mut c, now);
        // Confirms only what was sent last.
        let last = c.next_datagram.wrapping_sub(1);
        c.receive(&report(FLAG_ACK, last, last), now).unwrap();
        if c.given_up() {
            return;
        }
    }
    panic!("still open after a minute");
}

/// Without any acknowledgement the peer is gone, also when all datagrams time out together.
#[test]
fn silence_counts_from_the_last_acknowledgement() {
    let (mut c, start) = conn();
    c.logged_in();
    c.send_game(b"one datagram");
    let mut now = start;
    while now.saturating_duration_since(start) < STALL_TIMEOUT + Duration::from_secs(1) {
        flush(&mut c, now);
        now += Duration::from_millis(10);
    }
    assert!(c.stalled(now));
}

/// Before the login a peer may hold only what a login needs.
#[test]
fn split_messages_before_the_login_are_smaller() {
    let part = |id: u16, index: u32, seq: u32| {
        let mut d = vec![FLAG_VALID];
        write_u24(&mut d, seq);
        d.push(0x40 | FRAME_SPLIT);
        d.extend_from_slice(&(1400u16 * 8).to_be_bytes());
        write_u24(&mut d, seq);
        d.extend_from_slice(&8000u32.to_be_bytes());
        d.extend_from_slice(&id.to_be_bytes());
        d.extend_from_slice(&index.to_be_bytes());
        d.extend_from_slice(&[9; 1400]);
        d
    };
    let held = |logged_in: bool| {
        let (mut c, mut now) = conn();
        if logged_in {
            c.logged_in();
        }
        for seq in 0..8000u32 {
            now += Duration::from_millis(1);
            let id = u16::try_from(seq % 4).unwrap();
            if c.receive(&part(id, seq / 4, seq), now).is_err() {
                break;
            }
        }
        c.buffered
    };
    let before = held(false);
    assert!(before <= (3 << 20) + 1400, "{before}");
    let after = held(true);
    assert!((4 << 20..=9 << 20).contains(&after), "{after}");
}

/// Datagrams in the peer's name that name no sequence the connection uses are dropped: the
/// connection goes on and nothing of them reaches the game.
#[test]
fn foreign_datagrams_do_not_end_the_connection() {
    let (mut c, now) = conn();
    let mut frame = |head: &[u8]| {
        let mut d = vec![FLAG_VALID, 9, 0, 0];
        d.extend_from_slice(head);
        c.receive(&d, now).map(|r| r.game.len())
    };
    // A cut frame, an order channel that does not exist, split parts without a count and
    // unreliable, and a game batch out of order.
    assert_eq!(frame(&[0x60]), Ok(0));
    assert_eq!(frame(&[0x60, 0, 8, 0, 0, 0, 0, 0, 0, 32, 1]), Ok(0));
    let count_zero = [0x50, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    assert_eq!(frame(&count_zero), Ok(0));
    let unreliable = [0x10, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 1];
    assert_eq!(frame(&unreliable), Ok(0));
    for flag in [FLAG_ACK, FLAG_NAK] {
        let d = [FLAG_VALID | flag, 0, 1, 0, 0, 0, 0, 0xff, 0xff, 0];
        assert!(c.receive(&d, now).is_ok());
    }
    assert!(c.acks.is_empty() && c.splits.is_empty());
    // An unordered game batch is read and left out.
    let game = [FLAG_VALID, 9, 0, 0, 0, 0, 16, id::GAME, 1];
    assert_eq!(c.receive(&game, now).map(|r| r.game.len()), Ok(0));
}

/// A link that loses packets, delays them and goes away for a while.
struct Link {
    delay: Duration,
    /// Lost datagrams per 256.
    loss: u8,
    outage: std::ops::Range<Duration>,
    seed: u32,
    /// Arrival time, to the client, datagram.
    wire: VecDeque<(Instant, bool, Vec<u8>)>,
}

impl Link {
    fn put(&mut self, at: Duration, now: Instant, to_client: bool, d: Vec<u8>) {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let lost = self.seed.to_be_bytes()[0] < self.loss || self.outage.contains(&at);
        if !lost {
            self.wire.push_back((now + self.delay, to_client, d));
        }
    }
}

/// Sends 12 MiB in messages as the chunks of a join come (never more than half a MiB ahead);
/// how long it took.
fn transfer(delay: u64, loss: u8, outage: std::ops::Range<Duration>) -> Duration {
    let (mut server, start) = conn();
    // The game holds as many parts as the server's window brings.
    let limits = Limits {
        max_concurrent_splits: WINDOW,
        max_out_of_order: WINDOW,
        ..Limits::default()
    };
    let mut client = RakConn::new(server.peer, MTU, limits, start);
    server.logged_in();
    client.logged_in();
    let mut link = Link {
        delay: Duration::from_millis(delay),
        loss,
        outage,
        seed: 42,
        wire: VecDeque::new(),
    };
    let message = vec![5; 48 << 10];
    let (mut sent, mut got) = (0, 0);
    let mut now = start;
    while got < 256 {
        let at = now.saturating_duration_since(start);
        assert!(at < Duration::from_secs(120), "{got} of 256 after {at:?}");
        assert!(!server.given_up(), "given up after {at:?}");
        assert!(!server.stalled(now), "stalled after {at:?}");
        assert!(!server.overloaded());
        while sent < 256 && server.backlog() < 512 << 10 {
            server.send_game(&message);
            sent += 1;
        }
        for d in flush(&mut server, now) {
            link.put(at, now, true, d);
        }
        for d in flush(&mut client, now) {
            link.put(at, now, false, d);
        }
        while link.wire.front().is_some_and(|(t, ..)| *t <= now) {
            let Some((_, to_client, d)) = link.wire.pop_front() else {
                break;
            };
            if to_client {
                got += client.receive(&d, now).unwrap().game.len();
            } else {
                server.receive(&d, now).unwrap();
            }
        }
        now += Duration::from_millis(10);
    }
    now.saturating_duration_since(start)
}

/// Players on bad links stay connected and get their world.
#[test]
fn bad_links_keep_the_connection() {
    let none = Duration::ZERO..Duration::ZERO;
    let good = transfer(20, 0, none.clone());
    assert!(good < Duration::from_secs(10), "{good:?}");
    // 10 % and 30 % loss, a satellite link, and a phone without signal for six seconds.
    transfer(40, 26, none.clone());
    transfer(75, 77, none.clone());
    transfer(400, 5, none);
    transfer(
        40,
        5,
        Duration::from_millis(500)..Duration::from_millis(6500),
    );
}

/// Messages too far ahead of a lost one come again: nothing is confirmed and then dropped.
#[test]
fn messages_without_room_are_sent_again() {
    let (mut server, start) = conn();
    let (mut client, _) = conn();
    server.logged_in();
    // Each message fills a datagram, and the client holds 128 out of order before its login.
    for i in 0..400u32 {
        let mut message = vec![0; 1200];
        message[..4].copy_from_slice(&i.to_be_bytes());
        server.send_game(&message);
    }
    let mut got = Vec::new();
    let mut now = start;
    for round in 0..200 {
        for (i, d) in flush(&mut server, now).into_iter().enumerate() {
            // The first datagram is lost once.
            if (round, i) != (0, 0) {
                got.extend(client.receive(&d, now).unwrap().game);
            }
        }
        for d in flush(&mut client, now) {
            server.receive(&d, now).unwrap();
        }
        now += Duration::from_millis(50);
    }
    let order: Vec<u32> = got
        .iter()
        .map(|m| u32::from_be_bytes(m[..4].try_into().unwrap()))
        .collect();
    assert_eq!(order, (0..400).collect::<Vec<_>>());
}
