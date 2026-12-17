//! `hybrid memory`: the process's resident memory and what it is made of.

use hybrid_protocol::text::Component;
use hybrid_protocol::text::style;

use super::{
    Detail, ServerFacts, WorldSnapshot, bytes_or_unknown, field, limit_text, lines_hover, short, t,
    value,
};
use crate::diagnostics;
use crate::global::Global;

/// `hybrid memory`.
pub(super) fn memory(
    _: &Global,
    facts: &ServerFacts,
    worlds: &[WorldSnapshot],
    _: Detail,
    _: Option<&str>,
) -> Vec<Component> {
    memory_impl(
        facts,
        worlds,
        hybrid_platform::limits::process(),
        hybrid_platform::limits::huge_page_memory(),
    )
}

/// The lines of `hybrid memory`: the parts the server counts (world data, cached chunk
/// packets, network buffers), the program's file pages, the allocator's reserve and what lies
/// outside the allocator's pages where the system and the allocator tell them, and the rest of
/// the heap as "Other"; `huge_pages` is the resident memory in transparent huge pages.
pub(super) fn memory_impl(
    facts: &ServerFacts,
    worlds: &[WorldSnapshot],
    process: hybrid_platform::limits::ProcessStats,
    huge_pages: Option<u64>,
) -> Vec<Component> {
    let mut hover = vec![format!("Peak: {}", bytes_or_unknown(process.peak))];
    if let Some(huge) = huge_pages.filter(|&h| h > 0) {
        hover.push(format!(
            "In transparent huge pages: {}\n(performance.memory.huge-pages)",
            diagnostics::bytes(huge)
        ));
    }
    let mut lines = vec![
        style::header(t("memory", "Hybrid memory", vec![])),
        lines_hover(
            style::text(t(
                "memory.process",
                "Process: %s of %s",
                vec![
                    value(bytes_or_unknown(process.rss)),
                    value(limit_text(facts.memory_limit)),
                ],
            )),
            &hover,
        ),
    ];
    // Heap parts the server counts itself.
    let mut counted = 0u64;
    for (key, label, about, per) in world_parts(worlds) {
        let bytes: u64 = per.iter().map(|(_, b)| b).sum();
        counted += bytes;
        let mut hover: Vec<String> = Vec::new();
        if !about.is_empty() {
            hover.push(about.to_owned());
        }
        hover.extend(
            per.iter()
                .filter(|(w, _)| !w.is_empty())
                .map(|(w, b)| format!("{}: {}", short(w), diagnostics::bytes(*b))),
        );
        lines.push(part(key, label, bytes, &hover));
    }
    let generation = generation_part(worlds);
    counted += generation.0;
    lines.push(part(
        "memory.generation",
        "Chunk generation",
        generation.0,
        &generation.1,
    ));
    if let Some(net) = facts.net {
        let buffers = net.buffers as u64;
        counted += buffers;
        lines.push(part(
            "memory.network",
            "Network buffers",
            buffers,
            &net_hover(net),
        ));
    }
    // The program's code and constant tables: resident memory the process does not own.
    let program = process
        .rss
        .zip(process.owned)
        .map(|(rss, owned)| rss.saturating_sub(owned));
    let reserve = facts.allocator.reserve;
    // What the process owns beyond the allocator's pages: thread stacks, the allocator's own
    // tables, memory other libraries map themselves.
    let outside = facts
        .allocator
        .active
        .zip(process.owned)
        .map(|(active, owned)| owned.saturating_sub(active + reserve.unwrap_or(0)));
    let system_parts = [
        (
            "memory.program",
            "Program",
            program,
            "Code and constant tables, read from the program file:\n\
             the system drops them when memory runs short\n\
             and reads them again when they are used",
        ),
        (
            "memory.reserve",
            "Allocator reserve",
            reserve,
            "Freed memory the allocator keeps for reuse:\n\
             it goes back to the system about a second after it was freed",
        ),
        (
            "memory.outside_heap",
            "Outside the heap",
            outside,
            "Memory outside the allocator's pages: the threads' stacks,\n\
             the allocator's own tables and what libraries map themselves\n\
             (such as the Open Bukkit Layer's JVM)",
        ),
    ];
    let mut known = counted;
    for (key, label, bytes, about) in system_parts {
        if let Some(bytes) = bytes {
            known += bytes;
            lines.push(part(key, label, bytes, &[about.to_owned()]));
        }
    }
    // With the allocator's pages known, "Other" is what of them the counted parts leave;
    // else what of the resident memory they leave.
    let other = match (facts.allocator.active, outside) {
        (Some(active), Some(_)) => Some(active.saturating_sub(counted)),
        _ => process.rss.map(|rss| rss.saturating_sub(known)),
    };
    lines.push(lines_hover(
        style::item(field(
            "memory.other",
            "Other",
            style::value(bytes_or_unknown(other)),
        )),
        &other_hover(facts, worlds, outside.is_none()),
    ));
    lines
}

/// What chunk generation holds: the state chunks being generated keep between their steps,
/// and the copies the jobs running now work on; with the hover per world.
fn generation_part(worlds: &[WorldSnapshot]) -> (u64, Vec<String>) {
    let mut bytes = 0u64;
    let mut hover = vec![
        "The state of the chunks being generated (between\n\
         their steps) and the chunk copies of the jobs running now"
            .to_owned(),
    ];
    for w in worlds {
        let Some(m) = &w.memory else {
            continue;
        };
        let (state, jobs) = (m.generation_state as u64, m.generation as u64);
        bytes += state + jobs;
        if state + jobs > 0 {
            hover.push(format!(
                "{}: {} state, {} in {} jobs",
                short(&w.dimension),
                diagnostics::bytes(state),
                diagnostics::bytes(jobs),
                m.generation_jobs
            ));
        }
    }
    (bytes, hover)
}

/// The hover of the network line: the connections and what is queued for them.
fn net_hover(net: hybrid_net::NetMemory) -> Vec<String> {
    let mut hover = vec!["Receive and send buffers of the connections".to_owned()];
    hover.push(format!("{} connections", net.connections));
    if let Some(each) = net.buffers.checked_div(net.connections) {
        hover.push(format!(
            "{} per connection",
            diagnostics::bytes(each as u64)
        ));
    }
    hover.push(format!(
        "Queued to send: {}\n(chunk packets in the queues are shared with\nthe cached chunk packets)",
        diagnostics::bytes(net.queued as u64)
    ));
    hover
}

/// A part of the memory as a line with its hover lines.
fn part(key: &str, label: &str, bytes: u64, hover: &[String]) -> Component {
    let line = style::item(field(key, label, style::value(diagnostics::bytes(bytes))));
    if hover.is_empty() {
        line
    } else {
        lines_hover(line, hover)
    }
}

/// A part the worlds count: key, label, what it holds, and the bytes per world.
type WorldPart = (&'static str, &'static str, &'static str, Vec<(String, u64)>);

/// The parts the worlds count (and the tick history).
fn world_parts(worlds: &[WorldSnapshot]) -> [WorldPart; 5] {
    let per_world = |f: fn(&diagnostics::WorldMemory) -> usize| -> Vec<(String, u64)> {
        worlds
            .iter()
            .map(|w| {
                (
                    w.dimension.clone(),
                    w.memory.as_ref().map_or(0, |m| f(m) as u64),
                )
            })
            .collect()
    };
    [
        (
            "memory.chunks",
            "Chunks",
            "Blocks, light and heightmaps, and the tags stored\n\
             with them (entities and POI of chunks not live, ticks)",
            per_world(|m| m.chunks + m.chunk_stored),
        ),
        ("memory.entities", "Entities", "", per_world(|m| m.entities)),
        (
            "memory.block_entities",
            "Block entities",
            "",
            per_world(|m| m.block_entities),
        ),
        (
            "memory.chunk_packets",
            "Chunk packets",
            "Encoded chunks cached for sending,\nshared by the players that load them",
            per_world(|m| m.packets),
        ),
        (
            "memory.tick_history",
            "Tick history",
            "",
            vec![(String::new(), (crate::tick_rate::HISTORY * 8) as u64)],
        ),
    ]
}

/// What "Other" holds: the game's data, the world generators in memory, the plugins; with
/// `everything_else` also what lies outside the allocator's pages.
fn other_hover(
    facts: &ServerFacts,
    worlds: &[WorldSnapshot],
    everything_else: bool,
) -> Vec<String> {
    let generators: Vec<&str> = worlds
        .iter()
        .filter(|w| w.memory.is_some_and(|m| m.generator))
        .map(|w| short(&w.dimension))
        .collect();
    let mut other = vec![
        "Game data and registries, caches, the work buffers".to_owned(),
        "of chunk generation and light, the allocator's gaps".to_owned(),
    ];
    if everything_else {
        other.push("Thread stacks, the allocator's own tables".to_owned());
    }
    other.push(if generators.is_empty() {
        "World generators: none in memory".to_owned()
    } else {
        format!("World generators of {}", generators.join(", "))
    });
    other.push(format!("and {} plugins", facts.plugins));
    if facts.jvm && everything_else {
        // The layer's JVM allocates outside Hybrid's accounting: its heap, code and
        // threads are part of the process's resident memory, so of "Other".
        other.push("Includes the Open Bukkit Layer's JVM (heap, code, threads)".to_owned());
    }
    other
}
