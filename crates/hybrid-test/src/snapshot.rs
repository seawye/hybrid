//! Loading a recorded world (`world.snapshot`) the same way as the scenario recorder.

/// Decorates every chunk that forcing `forced` decorates, one at a time in x, then z order,
/// before the forcing (`ScenarioRecorder.predecorate`, #499): Vanilla runs the features steps
/// of a snapshot's missing chunks in the order its worker threads finish their terrain, which
/// varies from run to run (#388), and features write into the neighbours. The recorder brings
/// their terrain first, all at once; the terrain does not depend on the order, and Hybrid's
/// tickets do not reach the terrain status (`MAX_TICKET_LEVEL`): each chunk's decoration
/// generates the terrain it needs. Returns the tickets to remove after the forcing.
pub(crate) fn predecorate(
    level: &mut hybrid_game::level::Level,
    forced: &[hybrid_base::ChunkPos],
) -> Result<Vec<hybrid_world::chunks::TicketId>, String> {
    use hybrid_base::ChunkPos;
    use hybrid_chunk::slots::ChunkStatus;
    use hybrid_game::level::FORCED_TICKET_LEVEL;
    use hybrid_world::chunks::{MAX_LEVEL, required_status};
    let (Some(min_x), Some(max_x), Some(min_z), Some(max_z)) = (
        forced.iter().map(|c| c.x).min(),
        forced.iter().map(|c| c.x).max(),
        forced.iter().map(|c| c.z).min(),
        forced.iter().map(|c| c.z).max(),
    ) else {
        return Ok(Vec::new());
    };
    // The rings around forced chunks whose level still asks for decorated chunks.
    let rings = (FORCED_TICKET_LEVEL..=MAX_LEVEL)
        .take_while(|&l| required_status(l).is_some_and(|s| s >= ChunkStatus::Features))
        .count();
    let ring = i32::try_from(rings).unwrap_or(0) - 1;
    let area = |r: i32| {
        (min_x - r..=max_x + r)
            .flat_map(move |x| (min_z - r..=max_z + r).map(move |z| ChunkPos::new(x, z)))
    };
    let mut tickets = Vec::new();
    for pos in area(ring) {
        let (ticket, reached) = level
            .chunks
            .add_tickets_for_status(&[pos], ChunkStatus::Features);
        tickets.extend(ticket);
        if !reached {
            return Err(format!("the snapshot chunk {pos:?} does not get decorated"));
        }
    }
    Ok(tickets)
}
