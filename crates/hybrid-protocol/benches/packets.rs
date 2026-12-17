//! Packet encoding and decoding: the tracker's movement packet framed for one connection
//! (plain, compressed, encrypted), an incoming movement packet split from the stream and
//! decoded, and zlib compression of a chunk-sized packet body.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    reason = "benchmark code builds its inputs by hand; the SEC-07 lints apply to the decoders, not to this"
)]

use microbench::{Bench, bench_group, bench_main, black_box};
use hybrid_protocol::compress::Codec;
use hybrid_protocol::frame::{FrameDecoder, FrameEncoder};
use hybrid_protocol::packets::play::clientbound::SetEntityMotion;
use hybrid_protocol::packets::play::serverbound::{MoveFlags, MovePlayerPosRot};
use hybrid_protocol::sets::ServerboundPlay;
use hybrid_protocol::types::{LpVec3, Vec3};
use hybrid_protocol::{Encode, Packet, State};

/// Vanilla's default network compression threshold.
const THRESHOLD: i32 = 256;

fn motion(i: i32) -> SetEntityMotion {
    SetEntityMotion {
        entity_id: 1000 + i,
        movement: LpVec3(Vec3::new(0.05, -0.0784, f64::from(i % 7) * 0.01)),
    }
}

/// A chunk-like packet body: palette indices with long runs and some noise.
fn chunk_body() -> Vec<u8> {
    let mut state = 0x9E37_79B9u32;
    (0..16 * 1024)
        .map(|i| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            if i % 64 < 48 {
                1
            } else {
                state.to_le_bytes()[0] & 7
            }
        })
        .collect()
}

fn encode(c: &mut Bench) {
    let mut group = c.benchmark_group("protocol/encode");
    let mut out = Vec::with_capacity(64 * 1024);
    for (name, threshold, cipher) in [
        ("motion_plain", None, false),
        ("motion_compressed", Some(THRESHOLD), false),
        ("motion_encrypted", Some(THRESHOLD), true),
    ] {
        let mut encoder = FrameEncoder::new();
        if let Some(threshold) = threshold {
            encoder.set_compression(threshold);
        }
        if cipher {
            encoder.enable_encryption(&[7; 16]);
        }
        let packets: Vec<SetEntityMotion> = (0..100).map(motion).collect();
        group.bench_function(format!("{name}_x100"), |b| {
            b.iter(|| {
                out.clear();
                for packet in &packets {
                    encoder.packet(packet, &mut out).unwrap();
                }
                out.len()
            });
        });
    }
    let body = chunk_body();
    let mut encoder = FrameEncoder::new();
    encoder.set_compression(THRESHOLD);
    group.bench_function("chunk_body_16k_compressed", |b| {
        b.iter(|| {
            out.clear();
            encoder.body(black_box(&body), &mut out).unwrap();
            out.len()
        });
    });
    group.finish();
}

fn decode(c: &mut Bench) {
    let mut group = c.benchmark_group("protocol/decode");
    let packet = MovePlayerPosRot {
        x: 100.5,
        y: 64.0,
        z: -20.25,
        y_rot: 90.0,
        x_rot: 10.0,
        flags: MoveFlags {
            on_ground: true,
            horizontal_collision: false,
        },
    };
    let mut body = Vec::new();
    hybrid_protocol::codec::write_varint(&mut body, MovePlayerPosRot::ID);
    packet.encode(&mut body);
    let mut encoder = FrameEncoder::new();
    encoder.set_compression(THRESHOLD);
    let mut stream = Vec::new();
    for _ in 0..100 {
        encoder.body(&body, &mut stream).unwrap();
    }
    let mut decoder = FrameDecoder::new();
    decoder.set_limits(State::Play.limits());
    decoder.set_compression(THRESHOLD);
    group.bench_function("move_player_pos_rot_x100", |b| {
        b.iter(|| {
            decoder.push(black_box(&stream));
            let mut n = 0;
            while let Some(frame) = decoder.next_frame().unwrap() {
                if let ServerboundPlay::MovePlayerPosRot(p) =
                    ServerboundPlay::decode(frame).unwrap()
                {
                    n += usize::from(p.flags.on_ground);
                }
            }
            n
        });
    });
    group.finish();
}

fn compression(c: &mut Bench) {
    let mut group = c.benchmark_group("protocol/zlib");
    let body = chunk_body();
    let mut codec = Codec::default();
    let mut compressed = Vec::new();
    codec.compress(&body, &mut compressed).unwrap();
    let mut out = Vec::with_capacity(body.len());
    group.bench_function("compress_16k", |b| {
        b.iter(|| {
            out.clear();
            codec.compress(black_box(&body), &mut out).unwrap();
            out.len()
        });
    });
    group.bench_function("decompress_16k", |b| {
        b.iter(|| {
            out.clear();
            codec
                .decompress(black_box(&compressed), body.len(), &mut out)
                .unwrap();
            out.len()
        });
    });
    group.finish();
}

bench_group!(benches, encode, decode, compression);
bench_main!(benches);
