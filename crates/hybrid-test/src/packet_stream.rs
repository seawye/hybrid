//! Packet-exact client parity (`"client_packets"` scenarios): every clientbound play packet a
//! scenario player got during a tick, in the order sent, byte for byte.
//!
//! Where [`crate::client_view`] turns the packets into the events a client shows, this
//! compares the stream itself: packet order (bundles included, as delimiters), every field,
//! the sounds and particles and how positions, velocities and angles are rounded on the wire.
//! The Java recorder writes the packets as `"wire":{"<player>":["<id + body hex>", ...]}` next
//! to `"packets"`; the scenario world hands its players' packets over as they were sent. Both
//! go through [`Wires`] into the frame's `wire`, one line per packet, the players by name and
//! each player's packets in order:
//!
//! `<player> <packet>:<id + body hex>`
//!
//! Chunk data and light (`level_chunk_with_light`, `light_update`, `chunks_biomes`) are
//! compared by length and 64-bit FNV-1a hash of id and body (`<packet>:<id hex>#<length>:<hash
//! hex>`): exact as well, without the bodies in the goldens; a light update adds its chunk
//! (`@<x>,<z>`). `HYBRID_WIRE_RAW=1` keeps the bodies whole on both sides (for a look at a
//! difference; the goldens must be recorded with it as well).
//!
//! What differs between two runs of the same server by itself is set to fixed values, field by
//! field, on both sides; nothing else is left out or reordered but the chunks of a batch and
//! the chunks of a tick's block broadcast:
//!
//! - consecutive `level_chunk_with_light` packets are compared as a set (sorted by their
//!   line): a batch sends the chunks nearest to the player first, and equally near ones in no
//!   defined order (Vanilla: hash set order; Hybrid: the order its parallel jobs finish);
//! - a run of broadcast packets (`light_update`, `block_update`, `section_blocks_update`,
//!   `block_entity_data`) is compared chunk by chunk in chunk order, each chunk's packets in
//!   the order sent: Vanilla broadcasts the changed chunks in identity hash order;
//! - the recorder writes the heightmaps of a chunk packet in type order, the attributes of
//!   `update_attributes` and the clocks of `set_time` in id order: Vanilla collects them in
//!   hash maps and sets keyed by identity, whose order changes from run to run;
//!
//! - the seeds of `sound` and `sound_entity` (their last 8 bytes) are 0: both servers draw them
//!   from a random of their own that nothing seeds (the client picks a sound's variant by it);
//! - the UUIDs of `boss_event` are numbered in the order the client first got them
//!   (`0000...0001`, ...): both servers create them at random;
//! - the times at which advancement criteria were obtained (`update_advancements`) are 0: wall
//!   clock;
//! - the ids of `keep_alive` (their last 8 bytes) are 0: wall clock.
//!
//! The tick a player joins in is left out of the stream: the recorder places the player in
//! the world's game mode and then moves it and sets the scenario's, the scenario world joins it
//! as specified, so their join packets differ by harness, not by game (the client view still
//! compares that tick).
//!
//! [`check`] compares the streams of the serial and the parallel run with the Vanilla
//! recording once the rest of the scenario matches. Known differences are listed per scenario
//! in `scenarios/packet-divergences/<scenario>.toml` (`cause`, and `ticks` as ranges like
//! `"1-3,7"`): a tick that differs and is not listed fails the scenario; a listed tick that
//! matches now is reported (remove it), without failing, since a stream that matches only on
//! some runs must not fail others. `HYBRID_PACKET_DIVERGENCES=write` writes the ticks that
//! differ into the scenario's file instead (`add`: adds them to those listed), keeping its
//! cause; `HYBRID_WIRE_DUMP=<dir>` writes both streams of each scenario (serial run) as
//! `<scenario>.vanilla` and `<scenario>.hybrid` (`<tick> <line>` each) into `<dir>`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use hybrid_base::{BlockPos, SectionPos};
use hybrid_protocol::codec::Reader;
use hybrid_protocol::ids::play::clientbound as ids;

use crate::scenario::Scenario;
use crate::trace::Trace;

/// The packets compared by length and hash of id and body.
const DIGESTED: [i32; 3] = [
    ids::LEVEL_CHUNK_WITH_LIGHT,
    ids::LIGHT_UPDATE,
    ids::CHUNKS_BIOMES,
];

/// The packet stream of one scenario player's client.
#[derive(Clone, Debug, Default)]
struct Wire {
    /// Boss bar UUIDs in the order the client first got them.
    bosses: Vec<[u8; 16]>,
    /// Whether the client got its join tick.
    joined: bool,
}

/// The packet streams of the scenario players, by name.
#[derive(Clone, Debug, Default)]
pub struct Wires(HashMap<String, Wire>);

/// One packet as the recorder writes it: raw (`id + body`) or as length and hash.
#[derive(Debug)]
pub enum Recorded<'a> {
    /// The packet's id and body.
    Raw(&'a [u8]),
    /// The id's hex, the length and the hash hex of a [`DIGESTED`] packet.
    Digest(&'a str),
}

/// The line prefix of a chunk's data.
const CHUNK: &str = "level_chunk_with_light:";

/// FNV-1a, 64 bits.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// The packet's id and the length of its VarInt.
fn id_of(packet: &[u8]) -> Option<(i32, usize)> {
    let mut r = Reader::new(packet);
    let id = r.varint().ok()?;
    Some((id, packet.len() - r.remaining()))
}

fn name_of(id: i32) -> &'static str {
    usize::try_from(id)
        .ok()
        .and_then(|i| ids::NAMES.get(i))
        .map_or("?", |n| n.trim_start_matches("minecraft:"))
}

/// `<packet>:<id + body hex>`: the line of a packet as it is.
pub(crate) fn line(packet: &[u8]) -> String {
    match id_of(packet) {
        Some((id, _)) => format!("{}:{}", name_of(id), hex(packet)),
        None => format!("?:{}", hex(packet)),
    }
}

impl Wire {
    /// The packet with what differs between runs by itself set to fixed values (see the
    /// module documentation).
    fn normalise(&mut self, packet: &[u8]) -> Vec<u8> {
        let mut out = packet.to_vec();
        let Some((id, at)) = id_of(packet) else {
            return out;
        };
        let len = out.len();
        match id {
            ids::SOUND | ids::SOUND_ENTITY | ids::KEEP_ALIVE if len >= at + 8 => {
                out[len - 8..].fill(0);
            }
            ids::BOSS_EVENT if len >= at + 16 => {
                let mut uuid = [0; 16];
                uuid.copy_from_slice(&out[at..at + 16]);
                let n = self
                    .bosses
                    .iter()
                    .position(|u| *u == uuid)
                    .unwrap_or_else(|| {
                        self.bosses.push(uuid);
                        self.bosses.len() - 1
                    });
                out[at..at + 16].copy_from_slice(&(n as u128 + 1).to_be_bytes());
            }
            ids::UPDATE_ADVANCEMENTS => {
                use hybrid_protocol::sets::ClientboundPlay;
                if let Ok(ClientboundPlay::UpdateAdvancements(mut p)) =
                    ClientboundPlay::decode(packet)
                {
                    for progress in &mut p.progress {
                        for (_, obtained) in &mut progress.criteria {
                            if obtained.is_some() {
                                *obtained = Some(0);
                            }
                        }
                    }
                    out = ClientboundPlay::UpdateAdvancements(p).encode_body();
                }
            }
            _ => {}
        }
        out
    }

    /// The lines of one tick (without the player's name).
    fn tick<'a>(&mut self, packets: impl IntoIterator<Item = Recorded<'a>>) -> Vec<String> {
        let mut texts: Vec<String> = Vec::new();
        // Where the current run of chunks starts.
        let mut chunks = 0;
        for packet in packets {
            let text = match packet {
                Recorded::Raw(p) => match id_of(p) {
                    Some((id, at))
                        if DIGESTED.contains(&id)
                            && std::env::var_os("HYBRID_WIRE_RAW").is_none() =>
                    {
                        let mut text = format!(
                            "{}:{}#{}:{:016x}",
                            name_of(id),
                            hex(&p[..at]),
                            p.len(),
                            fnv(p)
                        );
                        if id == ids::LIGHT_UPDATE {
                            let mut r = Reader::new(&p[at..]);
                            if let (Ok(x), Ok(z)) = (r.varint(), r.varint()) {
                                let _ = write!(text, "@{x},{z}");
                            }
                        }
                        text
                    }
                    Some((id, _)) => format!("{}:{}", name_of(id), hex(&self.normalise(p))),
                    None => format!("?:{}", hex(p)),
                },
                Recorded::Digest(d) => {
                    let id = d
                        .split('#')
                        .next()
                        .and_then(crate::trace::unhex)
                        .and_then(|b| id_of(&b))
                        .map_or(-1, |(id, _)| id);
                    format!("{}:{d}", name_of(id))
                }
            };
            if !text.starts_with(CHUNK) {
                texts[chunks..].sort_unstable();
                chunks = texts.len() + 1;
            }
            texts.push(text);
        }
        if chunks < texts.len() {
            texts[chunks..].sort_unstable();
        }
        sort_broadcasts(&mut texts);
        if std::mem::replace(&mut self.joined, true) {
            texts
        } else {
            Vec::new()
        }
    }
}

/// The packets a chunk broadcasts its changes with (`ChunkHolder.broadcastChanges`).
const BROADCAST: [&str; 4] = [
    "light_update:",
    "block_update:",
    "section_blocks_update:",
    "block_entity_data:",
];

/// The chunk of a [`BROADCAST`] line: the position after `@` of a light update, else the
/// block or section position the body starts with.
fn broadcast_chunk(line: &str) -> Option<(i32, i32)> {
    if line.starts_with("light_update:") {
        let (x, z) = line.rsplit_once('@')?.1.split_once(',')?;
        return Some((x.parse().ok()?, z.parse().ok()?));
    }
    let bytes = crate::trace::unhex(line.split_once(':')?.1)?;
    let (_, at) = id_of(&bytes)?;
    let long = i64::from_be_bytes(bytes.get(at..at + 8)?.try_into().ok()?);
    let chunk = if line.starts_with("section_blocks_update:") {
        SectionPos::from_long(long).chunk()
    } else {
        BlockPos::from_long(long).chunk()
    };
    Some((chunk.x, chunk.z))
}

/// Puts the chunks' broadcasts of a tick in chunk order: Vanilla broadcasts the chunks with
/// changes in the order of a set of their holders by identity hash, which changes from run to
/// run. A chunk's packets (its light update first, then its sections, each with its block
/// entities) stay together and in their order.
fn sort_broadcasts(texts: &mut [String]) {
    let mut i = 0;
    while i < texts.len() {
        if !BROADCAST.iter().any(|p| texts[i].starts_with(p)) {
            i += 1;
            continue;
        }
        let start = i;
        while i < texts.len() && BROADCAST.iter().any(|p| texts[i].starts_with(p)) {
            i += 1;
        }
        // The run's chunk groups: a new one at a light update or another chunk.
        let mut groups: Vec<ChunkGroup> = Vec::new();
        for line in &texts[start..i] {
            let chunk = broadcast_chunk(line);
            match groups.last_mut() {
                Some((c, lines)) if *c == chunk && !line.starts_with("light_update:") => {
                    lines.push(line.clone());
                }
                _ => groups.push((chunk, vec![line.clone()])),
            }
        }
        groups.sort_by_key(|(chunk, _)| *chunk);
        for (slot, line) in texts[start..i]
            .iter_mut()
            .zip(groups.into_iter().flat_map(|(_, lines)| lines))
        {
            *slot = line;
        }
    }
}

impl Wires {
    /// The lines of one tick from every player's packets, by player name, each player's in
    /// the order the packets were sent.
    pub fn frame<'a>(
        &mut self,
        players: impl IntoIterator<Item = (&'a str, Vec<Recorded<'a>>)>,
    ) -> Vec<String> {
        let players: BTreeMap<&str, Vec<Recorded<'a>>> = players.into_iter().collect();
        let mut out = Vec::new();
        for (name, packets) in players {
            let wire = self.0.entry(name.to_owned()).or_default();
            out.extend(
                wire.tick(packets)
                    .into_iter()
                    .map(|l| format!("{name} {l}")),
            );
        }
        out
    }
}

/// A chunk's packets in a broadcast run (`None`: packets of no chunk).
type ChunkGroup = (Option<(i32, i32)>, Vec<String>);

/// The ticks whose streams differ between `expected` and `actual`.
fn differing(expected: &Trace, actual: &Trace) -> BTreeSet<u32> {
    let mut ticks: BTreeSet<u32> = expected
        .frames
        .iter()
        .zip(&actual.frames)
        .filter(|(e, a)| e.wire != a.wire)
        .map(|(e, _)| e.tick)
        .collect();
    if let Some(f) = expected.frames.get(actual.frames.len()) {
        ticks.insert(f.tick);
    }
    ticks
}

/// `"1-3,7"` from ticks.
fn ranges(ticks: &BTreeSet<u32>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut run: Option<(u32, u32)> = None;
    for &t in ticks {
        run = match run {
            Some((a, b)) if t == b + 1 => Some((a, t)),
            Some((a, b)) => {
                out.push(if a == b {
                    a.to_string()
                } else {
                    format!("{a}-{b}")
                });
                Some((t, t))
            }
            None => Some((t, t)),
        };
    }
    if let Some((a, b)) = run {
        out.push(if a == b {
            a.to_string()
        } else {
            format!("{a}-{b}")
        });
    }
    out.join(",")
}

/// Ticks from `"1-3,7"`.
fn parse_ranges(text: &str) -> Option<BTreeSet<u32>> {
    let mut ticks = BTreeSet::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let (a, b): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        ticks.extend(a..=b);
    }
    Some(ticks)
}

/// The known differences of a scenario: cause and ticks.
fn known(path: &Path) -> Result<Option<(String, BTreeSet<u32>)>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let table: toml::Table = text
        .parse()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let cause = table
        .get("cause")
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let ticks = table
        .get("ticks")
        .and_then(toml::Value::as_str)
        .and_then(parse_ranges)
        .ok_or_else(|| format!("{}: needs ticks like \"1-3,7\"", path.display()))?;
    Ok(Some((cause, ticks)))
}

/// The first differing packet of each tick in `ticks` (at most `limit` ticks).
fn describe(expected: &Trace, actual: &Trace, ticks: &BTreeSet<u32>, limit: usize) -> Vec<String> {
    let cut = |l: &str| l.chars().take(160).collect::<String>();
    let mut out = Vec::new();
    for (e, a) in expected.frames.iter().zip(&actual.frames) {
        if !ticks.contains(&e.tick) {
            continue;
        }
        if out.len() >= limit {
            out.push(format!("... and {} more ticks", ticks.len() - limit));
            break;
        }
        let i = e
            .wire
            .iter()
            .zip(&a.wire)
            .take_while(|(x, y)| x == y)
            .count();
        out.push(format!(
            "tick {}: packet {i} of {} (expected {}): `{}`, expected `{}`",
            e.tick,
            a.wire.len(),
            e.wire.len(),
            a.wire
                .get(i)
                .map_or_else(|| "nothing".to_owned(), |l| cut(l)),
            e.wire
                .get(i)
                .map_or_else(|| "nothing".to_owned(), |l| cut(l)),
        ));
    }
    out
}

/// Writes the streams of both traces for `HYBRID_WIRE_DUMP`.
fn dump(dir: &str, name: &str, expected: &Trace, actual: &Trace) {
    for (side, trace) in [("vanilla", expected), ("hybrid", actual)] {
        let mut text = String::new();
        for f in &trace.frames {
            for l in &f.wire {
                let _ = writeln!(text, "{} {l}", f.tick);
            }
        }
        let path = Path::new(dir).join(format!("{name}.{side}"));
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("{}: {e}", path.display());
        }
    }
}

/// Compares the packet streams of the serial and the parallel run with the Vanilla
/// recording `expected` (see the module documentation).
pub fn check(
    scenario: &Scenario,
    expected: &Trace,
    serial: &Trace,
    parallel: &Trace,
) -> Result<(), String> {
    if !scenario.world.client_packets {
        return Ok(());
    }
    let path = Scenario::dir()
        .join("packet-divergences")
        .join(format!("{}.toml", scenario.name));
    let known = known(&path)?;
    let mut ticks = differing(expected, serial);
    ticks.extend(differing(expected, parallel));
    if let Ok(dir) = std::env::var("HYBRID_WIRE_DUMP") {
        dump(&dir, &scenario.name, expected, serial);
    }
    match std::env::var("HYBRID_PACKET_DIVERGENCES").as_deref() {
        Ok(mode @ ("write" | "add")) => {
            let cause = known.as_ref().map_or("", |k| k.0.as_str());
            if mode == "add" {
                ticks.extend(known.iter().flat_map(|k| k.1.iter().copied()));
            }
            if ticks.is_empty() {
                let _ = std::fs::remove_file(&path);
                return Ok(());
            }
            let text = format!(
                "# Ticks whose packet stream differs from Vanilla's (hybrid-test \
                 packet_stream.rs).\ncause = {}\nticks = \"{}\"\n",
                toml::Value::from(cause),
                ranges(&ticks)
            );
            std::fs::create_dir_all(Scenario::dir().join("packet-divergences"))
                .map_err(|e| e.to_string())?;
            return std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()));
        }
        Ok(other) if !other.is_empty() => {
            return Err(format!(
                "HYBRID_PACKET_DIVERGENCES={other}: expected write or add"
            ));
        }
        _ => {}
    }
    let (cause, listed) = known.unwrap_or_default();
    let fixed: BTreeSet<u32> = listed.difference(&ticks).copied().collect();
    if !fixed.is_empty() {
        eprintln!(
            "{}: the packets of ticks {} match Vanilla now: remove them from {}",
            scenario.name,
            ranges(&fixed),
            path.display()
        );
    }
    let new: BTreeSet<u32> = ticks.difference(&listed).copied().collect();
    if new.is_empty() {
        return Ok(());
    }
    let actual = if differing(expected, serial).is_disjoint(&new) {
        parallel
    } else {
        serial
    };
    if let Ok(dir) = std::env::var("HYBRID_WIRE_DUMP") {
        dump(&dir, &scenario.name, expected, actual);
    }
    Err(format!(
        "the packets the clients got differ from Vanilla's in ticks {} ({}; known: {}):\n  {}",
        ranges(&new),
        if std::ptr::eq(actual, serial) {
            "serial run"
        } else {
            "parallel run"
        },
        if cause.is_empty() {
            "-"
        } else {
            cause.as_str()
        },
        describe(expected, actual, &new, 10).join("\n  ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `id` as VarInt.
    fn id(id: i32) -> Vec<u8> {
        let mut v = u32::try_from(id).unwrap();
        let mut out = Vec::new();
        loop {
            let b = u8::try_from(v & 0x7f).unwrap();
            v >>= 7;
            if v == 0 {
                out.push(b);
                return out;
            }
            out.push(b | 0x80);
        }
    }

    #[test]
    fn seeds_and_boss_bars_are_normalised_digests_match() {
        let mut sound = id(ids::SOUND);
        sound.extend([1, 2, 3]);
        sound.extend(42i64.to_be_bytes());
        let mut boss = id(ids::BOSS_EVENT);
        let at = boss.len();
        boss.extend([7; 16]);
        boss.push(5);
        let mut chunk = id(ids::LEVEL_CHUNK_WITH_LIGHT);
        let id_hex = hex(&chunk);
        chunk.extend([9, 9]);
        let digest = format!("{id_hex}#{}:{:016x}", chunk.len(), fnv(&chunk));
        let mut wires = Wires::default();
        assert!(wires.frame([("a", vec![])]).is_empty(), "join tick");
        let ours = wires.frame([(
            "a",
            vec![
                Recorded::Raw(&sound),
                Recorded::Raw(&boss),
                Recorded::Raw(&chunk),
            ],
        )]);
        let mut theirs = Wires::default();
        theirs.frame([("a", vec![])]);
        let mut sound2 = sound.clone();
        let n = sound2.len();
        sound2[n - 8..].copy_from_slice(&7i64.to_be_bytes());
        let mut boss2 = boss.clone();
        boss2[at..at + 16].fill(3);
        let recorded = theirs.frame([(
            "a",
            vec![
                Recorded::Raw(&sound2),
                Recorded::Raw(&boss2),
                Recorded::Digest(&digest),
            ],
        )]);
        assert_eq!(ours, recorded);
        assert!(ours[0].starts_with("a sound:"), "{ours:?}");
        assert!(
            ours[1].contains("00000000000000000000000000000001"),
            "{ours:?}"
        );
    }

    #[test]
    fn tick_ranges_round_trip() {
        let ticks = parse_ranges("1-3, 7,9-10").unwrap();
        assert_eq!(ranges(&ticks), "1-3,7,9-10");
        assert!(parse_ranges("x").is_none());
    }
}
