//! A protocol-level Distant Horizons client for a running server with the plugin: joins (an
//! offline-mode server), speaks the mod's protocol 17 on `distant_horizons:msg` and checks
//! every answer. The terrain records are decoded here from the protocol's description, not
//! with the plugin's encoder.
//!
//! `cargo run -p hybrid-distant --example probe -- 127.0.0.1:25565 [sections [seconds]]`
//!
//! It asks for the block-detail sections in a square of `sections` (default 3) around the
//! player, for a coarser section (must be split), one far away (out of range) and whether the
//! player's section changed (sync, both sides of the plugin's start), then prints what it got.
//! With a third argument it then waits that many seconds for changed terrain (change a block
//! near the player and save meanwhile). Exit code 0 when every answer is as the protocol says.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::too_many_lines,
    clippy::disallowed_methods,
    clippy::panic,
    clippy::assert_is_empty,
    reason = "a test tool: a failed step ends it"
)]

use std::collections::HashMap;
use std::net::TcpStream;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hybrid_protocol::client::TestClient;
use hybrid_protocol::codec::Reader as McReader;
use hybrid_protocol::packets::handshake::Intent;
use hybrid_protocol::packets::play::serverbound::{
    AcceptTeleportation, ChunkBatchReceived, CustomPayload, KeepAlive, PlayerLoaded,
};
use hybrid_protocol::sets::ClientboundPlay;
use hybrid_protocol::types::{Identifier, RawBytes};

const CHANNEL: &str = "distant_horizons:msg";

/// Big-endian reads that panic past the end (a short message is a failure).
struct Be<'a>(&'a [u8]);

impl Be<'_> {
    fn bytes(&mut self, n: usize) -> &[u8] {
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn u8(&mut self) -> u8 {
        self.bytes(1)[0]
    }
    fn u16(&mut self) -> u16 {
        u16::from_be_bytes(self.bytes(2).try_into().unwrap())
    }
    fn i32(&mut self) -> i32 {
        i32::from_be_bytes(self.bytes(4).try_into().unwrap())
    }
    fn i64(&mut self) -> i64 {
        i64::from_be_bytes(self.bytes(8).try_into().unwrap())
    }
    fn string(&mut self) -> String {
        let n = usize::from(self.u16());
        String::from_utf8(self.bytes(n).to_vec()).unwrap()
    }
    fn varint(&mut self) -> u32 {
        let mut v = 0u32;
        for shift in (0..35).step_by(7) {
            let b = self.u8();
            v |= u32::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                return v;
            }
        }
        panic!("varint too long");
    }
}

fn message(id: u16, body: &[u8]) -> Vec<u8> {
    let mut out = 17i16.to_be_bytes().to_vec();
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(body);
    out
}

fn string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn pack(detail: u8, x: i32, z: i32) -> i64 {
    i64::from(detail) | (i64::from(x) & 0xFFF_FFFF) << 8 | (i64::from(z) & 0xFFF_FFFF) << 36
}

fn millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// One zstd frame that states its content size, as the client requires.
fn blob(r: &mut Be<'_>) -> Vec<u8> {
    let len = r.i32() as usize;
    let data = r.bytes(len);
    let size = zstd::zstd_safe::get_frame_content_size(data)
        .expect("frame header")
        .expect("the frame states its content size");
    zstd::bulk::decompress(data, size as usize).unwrap()
}

/// What a terrain record holds.
#[derive(Debug, Default)]
struct Record {
    columns: usize,
    points: usize,
    mapping: Vec<String>,
}

/// Decodes the columns of one blob: five passes, the bottom predicted from the previous
/// point across columns; checks each column is contiguous from the world's top down.
fn columns(
    data: &[u8],
    count: usize,
    height: u32,
    record: &mut Record,
    steps: &[u8],
    cells: &[usize],
) {
    let mut r = Be(data);
    let counts: Vec<u32> = (0..count).map(|_| r.varint()).collect();
    let total: u32 = counts.iter().sum();
    let ids: Vec<u32> = (0..total).map(|_| r.varint()).collect();
    let heights: Vec<u32> = (0..total).map(|_| r.varint()).collect();
    let mut previous = 0i64;
    let mut bottoms = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        let predicted = previous - i64::from(heights[i]);
        let bottom = if id & 1 != 0 {
            let z = r.varint();
            predicted + i64::from((z >> 1) as i32 ^ -((z & 1) as i32))
        } else {
            predicted
        };
        bottoms.push(bottom);
        previous = bottom;
    }
    for id in &ids {
        if id & 2 != 0 {
            r.u8();
        }
    }
    assert!(r.0.is_empty(), "column blob has {} bytes left", r.0.len());
    let mut at = 0;
    for (c, &n) in counts.iter().enumerate() {
        let generated = steps[cells[c]] != 0;
        assert_eq!(
            generated,
            n > 0,
            "column {c}: points {n}, step {}",
            steps[cells[c]]
        );
        let mut top = i64::from(height);
        for _ in 0..n {
            let (id, h, bottom) = (ids[at] >> 2, heights[at], bottoms[at]);
            assert!(h >= 1, "a run without height");
            assert!(
                (id as usize) < record.mapping.len(),
                "id {id} beyond the mapping"
            );
            assert_eq!(
                bottom + i64::from(h),
                top,
                "column {c} has a gap or overlap"
            );
            top = bottom;
            at += 1;
        }
        if n > 0 {
            record.columns += 1;
            assert!(top >= 0, "column {c} reaches below the world");
        }
    }
    record.points += total as usize;
}

/// Decodes a terrain record and checks it.
fn record(data: &[u8], section: i64, height: u32) -> Record {
    let mut r = Be(data);
    assert_eq!(r.i64(), section, "the record's position");
    r.i32();
    let blobs: Vec<Vec<u8>> = (0..8).map(|_| blob(&mut r)).collect();
    assert_eq!(r.u8(), 3, "data format");
    assert_eq!(r.u8(), 4, "compression");
    let _flags = r.bytes(3);
    r.i64();
    r.i64();
    assert!(r.0.is_empty(), "record has {} bytes left", r.0.len());
    let steps = &blobs[5];
    assert_eq!(steps.len(), 4096);
    assert_eq!(blobs[6].len(), 4096);
    let mut m = Be(&blobs[7]);
    let mut out = Record {
        mapping: (0..m.i32()).map(|_| m.string()).collect(),
        ..Record::default()
    };
    assert!(m.0.is_empty());
    for entry in &out.mapping {
        let (biome, block) = entry.split_once("_DH-BSW_").expect("biome and block");
        assert!(biome.contains(':'), "biome {biome}");
        assert!(block == "AIR" || block.contains("_STATE_"), "block {block}");
    }
    let rects = [
        ((1, 63), (1, 63)),
        ((0, 64), (0, 1)),
        ((0, 64), (63, 64)),
        ((63, 64), (0, 64)),
        ((0, 1), (0, 64)),
    ];
    for (i, ((x0, x1), (z0, z1))) in rects.into_iter().enumerate() {
        let cells: Vec<usize> = (x0..x1)
            .flat_map(|x| (z0..z1).map(move |z| x * 64 + z))
            .collect();
        let mut part = Record {
            mapping: out.mapping.clone(),
            ..Record::default()
        };
        columns(&blobs[i], cells.len(), height, &mut part, steps, &cells);
        if i == 0 {
            out.columns += part.columns;
            out.points += part.points;
        }
    }
    out
}

/// Sends a section request (with `since`: whether it changed after that time).
fn ask(client: &mut TestClient<TcpStream>, key: &str, id: i32, section: i64, since: Option<i64>) {
    let mut body = id.to_be_bytes().to_vec();
    string(&mut body, key);
    body.extend_from_slice(&section.to_be_bytes());
    body.push(u8::from(since.is_some()));
    if let Some(t) = since {
        body.extend_from_slice(&t.to_be_bytes());
    }
    client
        .send(&CustomPayload {
            channel: Identifier::new(CHANNEL).unwrap(),
            data: RawBytes(message(7, &body)),
        })
        .unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let addr = args.get(1).map_or("127.0.0.1:25565", String::as_str);
    let square: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
    // With a third argument: after the answers, waits that many seconds for changed terrain.
    let wait_update: Option<u64> = args.get(3).and_then(|s| s.parse().ok());
    let mut updates = 0;
    let stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let mut client = TestClient::new(stream);
    client.handshake("localhost", 25565, Intent::Login).unwrap();
    client.login("dh_probe", None).unwrap();
    client.configure().unwrap();
    let send = |client: &mut TestClient<TcpStream>, data: Vec<u8>| {
        client
            .send(&CustomPayload {
                channel: Identifier::new(CHANNEL).unwrap(),
                data: RawBytes(data),
            })
            .unwrap();
    };
    let payload_id =
        <hybrid_protocol::packets::play::clientbound::CustomPayload as hybrid_protocol::Packet>::ID;
    let mut position: Option<(f64, f64)> = None;
    let mut level: Option<String> = None;
    let mut buffers: HashMap<i32, Vec<u8>> = HashMap::new();
    let mut expected: HashMap<i32, (&str, i64)> = HashMap::new();
    let mut failures = 0;
    let start = Instant::now();
    let world_height = 384;
    let mut announced = false;
    let mut waiting = std::collections::VecDeque::new();
    let mut next_id = 0i32;
    let limit = Duration::from_secs(120 + wait_update.unwrap_or(0));
    while start.elapsed() < limit {
        let frame = client.recv_raw().unwrap();
        let mut r = McReader::new(&frame);
        let id = r.varint().unwrap();
        if id == payload_id {
            let channel = r.string(32767).unwrap();
            let rest = r.take_rest();
            if channel == "minecraft:register" {
                announced |= rest.split(|&b| b == 0).any(|c| c == CHANNEL.as_bytes());
                continue;
            }
            if channel != CHANNEL {
                continue;
            }
            let mut m = Be(rest);
            assert_eq!(m.u16(), 17, "protocol version");
            match m.u16() {
                4 => {
                    let body = m.bytes(m.0.len()).to_vec();
                    assert_eq!(body.len(), 39, "session config length");
                    println!(
                        "session config from the server: plan {}, radius {} chunks, {} requests, bandwidth {} KB/s",
                        body[0],
                        i32::from_be_bytes(body[1..5].try_into().unwrap()),
                        i32::from_be_bytes(body[17..21].try_into().unwrap()),
                        i32::from_be_bytes(body[35..39].try_into().unwrap())
                    );
                }
                2 => {
                    let dimension = m.string();
                    let server_key = m.string();
                    let key = m.string();
                    let time = m.i64();
                    assert!(m.0.is_empty());
                    assert!((time - millis()).abs() < 60_000, "server time");
                    println!("level init: {dimension} -> key {key:?} (server key {server_key:?})");
                    level = Some(key.clone());
                    let (px, pz) = position.expect("position before level init");
                    let (sx, sz) = ((px.floor() as i32) >> 6, (pz.floor() as i32) >> 6);
                    let half = square / 2;
                    for dx in -half..=half {
                        for dz in -half..=half {
                            waiting.push_back(pack(6, sx + dx, sz + dz));
                        }
                    }
                    for (section, since, what) in [
                        (pack(7, sx >> 1, sz >> 1), None, "split"),
                        (pack(6, sx + 100_000, sz), None, "out of range"),
                        (pack(6, sx, sz), Some(millis() + 1000), "up to date"),
                        (pack(6, sx, sz), Some(0), "terrain"),
                    ] {
                        next_id += 1;
                        ask(&mut client, &key, next_id, section, since);
                        expected.insert(next_id, (what, section));
                    }
                    // At most 6 block-detail requests in flight, below the server's limit.
                    for _ in 0..6 {
                        if let Some(section) = waiting.pop_front() {
                            next_id += 1;
                            ask(&mut client, &key, next_id, section, None);
                            expected.insert(next_id, ("terrain", section));
                        }
                    }
                }
                10 => {
                    let buffer = m.i32();
                    let len = m.i32() as usize;
                    let data = m.bytes(len).to_vec();
                    let first = m.u8() != 0;
                    assert!(m.0.is_empty());
                    if first {
                        buffers.insert(buffer, data);
                    } else {
                        buffers
                            .get_mut(&buffer)
                            .expect("first split")
                            .extend_from_slice(&data);
                    }
                }
                answer @ (8 | 6) => {
                    let request = m.i32();
                    let (what, section) =
                        expected.remove(&request).expect("an answer to a request");
                    let got = if answer == 6 {
                        let kind = m.i32();
                        let text = m.string();
                        match kind {
                            0 => format!("rate limited ({text})"),
                            1 => "out of range".to_owned(),
                            2 => format!("rejected ({text})"),
                            3 => "split".to_owned(),
                            k => format!("unknown exception {k}"),
                        }
                    } else if m.u8() == 0 {
                        "up to date".to_owned()
                    } else {
                        let buffer = m.i32();
                        let beacons = m.i32();
                        m.bytes(beacons as usize * 16);
                        let data = buffers
                            .remove(&buffer)
                            .expect("streamed before the response");
                        let rec = record(&data, section, world_height);
                        println!(
                            "request {request}: {} bytes, {} of 3844 inner columns, {} points, {} block/biome ids",
                            data.len(),
                            rec.columns,
                            rec.points,
                            rec.mapping.len()
                        );
                        "terrain".to_owned()
                    };
                    assert!(m.0.is_empty(), "trailing bytes in answer");
                    let ok = got == what
                        || (what == "terrain" && got.starts_with("rejected (not generated"));
                    if !ok {
                        failures += 1;
                    }
                    println!(
                        "request {request} ({what}): {got}{}",
                        if ok { "" } else { "  <-- UNEXPECTED" }
                    );
                    if what == "terrain"
                        && let (Some(key), Some(section)) = (&level, waiting.pop_front())
                    {
                        next_id += 1;
                        ask(&mut client, key, next_id, section, None);
                        expected.insert(next_id, ("terrain", section));
                    }
                    if expected.is_empty() && wait_update.is_none() {
                        break;
                    }
                }
                9 => {
                    let key = m.string();
                    let buffer = m.i32();
                    let beacons = m.i32();
                    m.bytes(beacons as usize * 16);
                    assert!(m.0.is_empty());
                    assert_eq!(Some(&key), level.as_ref(), "the update's level");
                    let data = buffers.remove(&buffer).expect("streamed before the update");
                    let section = i64::from_be_bytes(data[..8].try_into().unwrap());
                    let rec = record(&data, section, world_height);
                    println!(
                        "changed terrain pushed: {} bytes, {} inner columns, {} points",
                        data.len(),
                        rec.columns,
                        rec.points
                    );
                    updates += 1;
                    if expected.is_empty() {
                        break;
                    }
                }
                other => println!("message {other} ({} bytes)", m.0.len()),
            }
            continue;
        }
        match ClientboundPlay::decode(&frame) {
            Ok(ClientboundPlay::KeepAlive(k)) => client.send(&KeepAlive { id: k.id }).unwrap(),
            Ok(ClientboundPlay::ChunkBatchFinished(_)) => client
                .send(&ChunkBatchReceived {
                    desired_chunks_per_tick: 64.0,
                })
                .unwrap(),
            Ok(ClientboundPlay::PlayerPosition(t)) => {
                let p = t.change.position;
                client
                    .send(&AcceptTeleportation {
                        id: t.teleport_id,
                        x: p.x,
                        y: p.y,
                        z: p.z,
                        y_rot: t.change.y_rot,
                        x_rot: t.change.x_rot,
                    })
                    .unwrap();
                if position.is_none() {
                    client.send(&PlayerLoaded).unwrap();
                    position = Some((p.x, p.z));
                    // The client's defaults, then the level key of its dimension.
                    let mut config = vec![0u8];
                    for v in [4096i32, 0, 0, 0, 20] {
                        config.extend_from_slice(&v.to_be_bytes());
                    }
                    config.push(1);
                    config.extend_from_slice(&256i32.to_be_bytes());
                    config.push(1);
                    for v in [4096i32, 50, 500] {
                        config.extend_from_slice(&v.to_be_bytes());
                    }
                    send(&mut client, message(4, &config));
                    let mut body = Vec::new();
                    string(&mut body, "minecraft:overworld");
                    send(&mut client, message(3, &body));
                }
            }
            Ok(ClientboundPlay::Disconnect(d)) => panic!("kicked: {}", d.reason.plain()),
            _ => {}
        }
    }
    assert!(announced, "the server announced the channel");
    assert!(level.is_some(), "no level init");
    if wait_update.is_some() && updates == 0 {
        println!("no changed terrain pushed");
        failures += 1;
    }
    if !expected.is_empty() {
        println!("{} requests unanswered", expected.len());
        failures += expected.len();
    }
    println!("{failures} failures");
    std::process::exit(i32::from(failures > 0));
}
