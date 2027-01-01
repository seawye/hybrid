use super::*;
use hybrid_protocol::tap::{Interceptor, Mask};

#[test]
fn pong_wakes_again_after_drain_and_shares_a_gated_wake() {
    use std::task::{Context, Waker};

    let gate = Arc::new(TickGate::default());
    let (out, mut rx, _) = Outbound::new(8 << 20, 1, Some(Arc::clone(&gate)), false);
    out.flush();
    let has_wake = || {
        let mut wake = std::pin::pin!(out.flushes.notify.notified());
        wake.as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready()
    };
    for time in [1, 2] {
        out.send_pong(time);
        assert!(has_wake());
        assert!(matches!(rx.try_recv(), Ok(Out::Body(_))));
    }
    gate.hold();
    out.send_pong(3);
    out.send_pong(4);
    assert!(!has_wake());
    gate.release();
    assert!(has_wake());
    assert!(!has_wake());
}

/// A peer that stops reading makes the write fail after the timeout instead of hanging;
/// one that reads gets everything.
#[test]
fn writes_give_up_without_progress() {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    else {
        panic!("runtime");
    };
    rt.block_on(async {
        let timeout = Duration::from_millis(50);
        let (mut stalled, _peer) = tokio::io::duplex(64);
        let mut open_conn = Closing {
            closed: Arc::new(AtomicBool::new(false)),
            deadline: None,
        };
        let r = write_bounded(&mut stalled, &[0; 4096], timeout, &mut open_conn).await;
        assert_eq!(r.map_err(|e| e.kind()), Err(std::io::ErrorKind::TimedOut));
        // A closed connection past its grace gives up even though the peer reads.
        let (mut reading, mut drain) = tokio::io::duplex(64);
        tokio::spawn(async move {
            let _ = tokio::io::copy(&mut drain, &mut tokio::io::sink()).await;
        });
        let mut closed = Closing {
            closed: Arc::new(AtomicBool::new(true)),
            deadline: Some(std::time::Instant::now()),
        };
        let r = write_bounded(&mut reading, &[0; 4096], timeout, &mut closed).await;
        assert_eq!(r.map_err(|e| e.kind()), Err(std::io::ErrorKind::TimedOut));
        let (mut open, mut reader) = tokio::io::duplex(64);
        let read = tokio::spawn(async move {
            let mut all = Vec::new();
            let _ = tokio::io::AsyncReadExt::read_to_end(&mut reader, &mut all).await;
            all.len()
        });
        assert!(
            write_bounded(
                &mut open,
                &[0; 4096],
                Duration::from_secs(5),
                &mut open_conn
            )
            .await
            .is_ok()
        );
        drop(open);
        assert_eq!(read.await.ok(), Some(4096));
    });
}

/// Listeners on packet ids 7 (rewritten per receiver), 8 (cancelled per receiver) and 9
/// (rewritten per broadcast).
struct Listeners;

impl Interceptor for Listeners {
    fn broadcast(&self, _: State, id: i32, body: &[u8]) -> Verdict<Vec<u8>> {
        if id == 9 {
            Verdict::Replace([body, &[0xbb]].concat())
        } else {
            Verdict::Pass
        }
    }
    fn clientbound(&self, peer: Peer, state: State, id: i32, body: &[u8]) -> Verdict<Vec<u8>> {
        assert_eq!(state, State::Play);
        match id {
            7 => Verdict::Replace([body, &[u8::try_from(peer.player).unwrap_or(0)]].concat()),
            8 => Verdict::Drop,
            _ => Verdict::Pass,
        }
    }
    fn clientbound_around(
        &self,
        peer: Peer,
        state: State,
        id: i32,
        body: &[u8],
        around: &mut Around,
    ) -> Verdict<Vec<u8>> {
        if id == 11 {
            around.before.push(vec![10, 1]);
            around
                .before
                .push(vec![10; hybrid_protocol::compress::MAX_UNCOMPRESSED + 1]);
            around.after.push(vec![10, 2]);
        }
        if id == 4 {
            around.before.push(vec![1, 0xaa]);
            around.after.push(vec![2, 0xbb]);
        }
        self.clientbound(peer, state, id, body)
    }
    fn serverbound(&self, _: Peer, _: State, _: i32, _: &[u8]) -> Verdict<Vec<u8>> {
        Verdict::Pass
    }
}

fn tap(listen: bool) -> OutTap {
    let tap = Arc::new(PacketTap::new());
    tap.install(Arc::new(Listeners));
    if listen {
        let mut mask = Mask::default();
        mask.set(Stage::Receiver, State::Play, 11);
        mask.set(Stage::Receiver, State::Play, 4);
        mask.set(Stage::Receiver, State::Play, 7);
        mask.set(Stage::Receiver, State::Play, 8);
        mask.set(Stage::Broadcast, State::Play, 9);
        tap.store(&mask);
    }
    let mut out = OutTap::new(
        tap,
        Peer {
            connection: 1,
            ..Peer::default()
        },
    );
    let mut codec = Codec::default();
    assert!(out.filter(Out::State(State::Play), &mut codec).is_none());
    assert!(
        out.filter(Out::Player(3, ([127, 0, 0, 1], 1).into()), &mut codec)
            .is_none()
    );
    out
}

fn bodies(msg: Option<Out>) -> Vec<Vec<u8>> {
    let mut bodies = Vec::new();
    match msg {
        Some(Out::Body(body)) => bodies.push(body),
        Some(Out::Shared(packet)) => bodies.push(packet.body().to_vec()),
        Some(Out::Batch(frames, threshold, _)) => {
            let walked = for_each_body(&frames, threshold, |body| {
                bodies.push(body.to_vec());
                Ok(true)
            });
            assert!(walked.is_ok(), "{walked:?}");
        }
        Some(other) => panic!("unexpected {other:?}"),
        None => {}
    }
    bodies
}

fn batch(packets: &[Vec<u8>], threshold: Option<usize>) -> Vec<u8> {
    let mut codec = Codec::default();
    let mut frames = Vec::new();
    for body in packets {
        let framed = encode_frame(body, threshold, &mut codec, &mut frames);
        assert!(framed.is_ok(), "{framed:?}");
    }
    frames
}

#[test]
fn listeners_send_packets_around_a_packet() {
    let mut tap = tap(true);
    let mut codec = Codec::default();
    let around = [vec![1, 0xaa], vec![4, 1], vec![2, 0xbb]];
    assert_eq!(
        bodies(tap.filter(Out::Body(vec![4, 1]), &mut codec)),
        around
    );
    let shared = Arc::new(SharedPacket::new(vec![4, 1]));
    assert_eq!(bodies(tap.filter(Out::Shared(shared), &mut codec)), around);
    let frames = batch(&[vec![5, 1], vec![4, 1], vec![8, 1]], Some(256));
    assert_eq!(
        bodies(tap.filter(
            Out::Batch(frames, Some(256), BatchMark::UNKNOWN),
            &mut codec
        )),
        [vec![5, 1], vec![1, 0xaa], vec![4, 1], vec![2, 0xbb]]
    );
}

#[test]
fn without_listeners_messages_pass_untouched() {
    let mut tap = tap(false);
    let mut codec = Codec::default();
    let frames = batch(&[vec![7, 1], vec![8, 2]], Some(256));
    let Some(Out::Batch(same, Some(256), _)) = tap.filter(
        Out::Batch(frames.clone(), Some(256), BatchMark::UNKNOWN),
        &mut codec,
    ) else {
        panic!("the batch passes");
    };
    assert_eq!(same, frames);
    let shared = Arc::new(SharedPacket::new(vec![9, 1]));
    let Some(Out::Shared(same)) = tap.filter(Out::Shared(Arc::clone(&shared)), &mut codec) else {
        panic!("the shared packet passes");
    };
    assert!(Arc::ptr_eq(&same, &shared));
}

#[test]
fn listeners_rewrite_and_cancel_single_and_shared_packets() {
    let mut tap = tap(true);
    let mut codec = Codec::default();
    assert_eq!(
        bodies(tap.filter(Out::Body(vec![7, 1]), &mut codec)),
        [[7, 1, 3]]
    );
    assert!(tap.filter(Out::Body(vec![8, 1]), &mut codec).is_none());
    assert_eq!(
        bodies(tap.filter(Out::Body(vec![5, 1]), &mut codec)),
        [[5, 1]]
    );
    // A body of its own passes the broadcast stage here.
    assert_eq!(
        bodies(tap.filter(Out::Body(vec![9, 1]), &mut codec)),
        [[9, 1, 0xbb]]
    );
    // Packets a plugin sends past the listeners.
    assert!(matches!(
        tap.filter(Out::Untapped(vec![8, 1]), &mut codec),
        Some(Out::Untapped(_))
    ));
    // One for play goes out in play only.
    let mut playing = |state| {
        assert!(tap.filter(Out::State(state), &mut codec).is_none());
        tap.filter(Out::Playing(vec![8, 1]), &mut codec).is_some()
    };
    assert!(!playing(State::Configuration));
    assert!(playing(State::Play));

    // A broadcast: every receiver gets the one replacement.
    let shared = Arc::new(SharedPacket::new(vec![9, 1]));
    let Some(Out::Shared(first)) = tap.filter(Out::Shared(Arc::clone(&shared)), &mut codec) else {
        panic!("still a shared packet");
    };
    let Some(Out::Shared(second)) = tap.filter(Out::Shared(Arc::clone(&shared)), &mut codec) else {
        panic!("still a shared packet");
    };
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(first.body(), [9, 1, 0xbb]);
    // Rewritten for this receiver: a copy of its own.
    let shared = Arc::new(SharedPacket::new(vec![7, 1]));
    assert!(matches!(
        tap.filter(Out::Shared(shared), &mut codec),
        Some(Out::Body(body)) if body == [7, 1, 3]
    ));
    let shared = Arc::new(SharedPacket::new(vec![8, 1]));
    assert!(tap.filter(Out::Shared(shared), &mut codec).is_none());
}

#[test]
fn batches_are_framed_anew_only_around_listened_packets() {
    let mut tap = tap(true);
    let mut codec = Codec::default();
    let big = [vec![5], vec![0x55; 600]].concat();
    for threshold in [None, Some(256)] {
        // No packet with a listener: the very same frames, also with a compressed one
        // (inflated to look inside, but not framed anew).
        let plain = batch(&[vec![5, 1], vec![6, 2]], threshold);
        let Some(Out::Batch(same, ..)) = tap.filter(
            Out::Batch(plain.clone(), threshold, BatchMark::UNKNOWN),
            &mut codec,
        ) else {
            panic!("the batch passes");
        };
        assert_eq!(same, plain);

        let mixed = batch(
            &[vec![5, 1], vec![7, 2], big.clone(), vec![8, 3], vec![6, 4]],
            threshold,
        );
        assert_eq!(
            bodies(tap.filter(Out::Batch(mixed, threshold, BatchMark::UNKNOWN), &mut codec)),
            [vec![5, 1], vec![7, 2, 3], big.clone(), vec![6, 4]]
        );
        // Everything cancelled: nothing is written.
        let cancelled = batch(&[vec![8, 1], vec![8, 2]], threshold);
        assert!(
            tap.filter(
                Out::Batch(cancelled, threshold, BatchMark::UNKNOWN),
                &mut codec
            )
            .is_none()
        );
    }
}

/// A virtual client that takes nothing reaches the outbound limit like a TCP client.
#[test]
fn an_idle_virtual_client_reaches_the_outbound_limit() {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    else {
        panic!("runtime");
    };
    rt.block_on(async {
        let (out, rx, queued) = Outbound::new(8 << 20, 1, None, false);
        let (to_client, mut from_server) = crate::body_channel(4096, 8 << 20);
        let writer = tokio::spawn(virtual_writer(
            to_client,
            rx,
            queued,
            out.sent_log(),
            Arc::new(PacketTap::new()),
            Peer::default(),
        ));
        let mut taken = 0;
        while taken < 100 && out.send_body(vec![0; 1 << 20]) {
            taken += 1;
            tokio::task::yield_now().await;
        }
        assert!(
            taken <= 17,
            "{taken} MiB held for a client that takes nothing"
        );
        assert!(out.close_cause().is_some());
        let mut got = 0;
        while from_server.recv().await.is_some() {
            got += 1;
        }
        assert_eq!(got, taken, "what was queued before still arrives");
        assert!(writer.await.is_ok());
    });
}

/// Many entities with large items shown in one tick do not close the connection, and small
/// packets still fit; without degrading they close it.
#[test]
fn large_items_shown_at_once_keep_the_connection() {
    let frame = |entity: i32| {
        encode_body(
            &hybrid_protocol::packets::play::clientbound::SetEntityData {
                entity_id: entity,
                items: hybrid_protocol::types::RawBytes(vec![7; 1_700_000]),
            },
        )
    };
    let (out, _rx, queued) = Outbound::new(8 << 20, 1, None, true);
    for entity in 0..20 {
        assert!(out.send_body(frame(entity)));
        assert!(out.send_body(vec![1, 2, 3]));
    }
    assert!(!out.is_closed());
    assert!(queued.load(Ordering::Relaxed) <= 4 << 20);
    let mut batch = Vec::new();
    for entity in 0..6 {
        let mut codec = hybrid_protocol::compress::Codec::default();
        assert!(
            hybrid_protocol::frame::encode_frame(&frame(entity), None, &mut codec, &mut batch)
                .is_ok()
        );
    }
    assert!(out.send_batch(batch, None, BatchMark::UNKNOWN));
    assert!(!out.is_closed());
    let (out, _rx, _queued) = Outbound::new(8 << 20, 1, None, false);
    assert!((0..20).any(|entity| !out.send_body(frame(entity))));
}

#[test]
fn receiver_batch_keeps_decisions_when_an_insertion_does_not_fit() {
    for threshold in [None, Some(0), Some(256)] {
        let packets = [vec![7, 1], vec![8, 2], vec![11], vec![6, 3]];
        let input = Out::Batch(batch(&packets, threshold), threshold, BatchMark::UNKNOWN);
        let output = tap(true).filter(input, &mut Codec::default());
        assert_eq!(
            bodies(output),
            [
                vec![7, 1, 3],
                vec![10, 1],
                vec![11],
                vec![10, 2],
                vec![6, 3]
            ]
        );
    }
}

#[test]
fn receiver_batch_reuses_unchanged_compressed_data() {
    let threshold = Some(256);
    let big = vec![5; 128 * 1024];
    let frames = batch(&[big], threshold);
    let start = frames.as_ptr();
    let input = Out::Batch(frames, threshold, BatchMark::UNKNOWN);
    let Some(Out::Batch(same, ..)) = tap(true).filter(input, &mut Codec::default()) else {
        panic!("pass-through batch missing");
    };
    assert_eq!(same.as_ptr(), start, "unchanged batch was rebuilt");
}

#[test]
fn receiver_batch_reframing_honors_single_packet_fallback() {
    use hybrid_protocol::packets::play::clientbound::{SetEntityData, SystemChat};
    for (id, degrade, stays_open) in [
        (SystemChat::ID, false, true),
        (SetEntityData::ID, true, true),
        (SetEntityData::ID, false, false),
    ] {
        let mut large = Vec::new();
        hybrid_protocol::codec::write_varint(&mut large, id);
        large.resize(hybrid_protocol::frame::MAX_FRAME + 1, 1);
        let frames = batch(&[vec![1], large, vec![2]], Some(256));
        let mut wire = Wire {
            encoder: FrameEncoder::new(),
            codec: Codec::default(),
            auto: None,
            buf: Vec::new(),
            adapter: None,
            play: true,
            degrade,
            warnings: LogLimit::default(),
        };
        let open = wire.write(Out::Batch(frames, Some(256), BatchMark::UNKNOWN));
        assert_eq!(open, stays_open, "packet {id}, degrade {degrade}");
        let sent = bodies(Some(Out::Batch(wire.buf, None, BatchMark::UNKNOWN)));
        if stays_open {
            assert_eq!(sent, [vec![1], vec![2]]);
        } else {
            assert_eq!(sent, [vec![1]]);
        }
    }
}
