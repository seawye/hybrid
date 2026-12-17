//! The answers to the players' tab completion requests, with plugins' `TAB_COMPLETE` handlers
//! and suggestion providers that may wait.

use hybrid_game::entities::Entities;
use hybrid_world::entity::EntityId;

use super::{CommandSource, SourceKind, player_source};
use crate::Parts;
use crate::WorldId;

/// Answers the latest tab completion request of each player of this world, once per tick
/// (`ServerCommandSuggestionsProvider`). The suggestions are found on the tick, so providers
/// run on the world's owner; a plugin's `TAB_COMPLETE` handlers then see them on a plugin
/// thread, off the tick. While a plugin has suggestion providers that may wait
/// (`ASYNC_SUGGEST`), the whole answer is made off the tick.
pub fn answer_suggestions(
    entities: &mut Entities,
    global: &Parts<'_>,
    frame: &dyn crate::CommandFrame,
    world: WorldId,
) {
    let pending: Vec<(EntityId, i32, String)> = entities
        .all_players_mut()
        .filter_map(|(id, p)| {
            p.connection
                .chat
                .suggestion
                .take()
                .map(|(rid, cmd)| (id, rid, cmd))
        })
        .collect();
    if pending.is_empty() {
        return;
    }
    let waits = frame.async_suggestions();
    let event = frame.wants_event(hybrid_abi::events::event::TAB_COMPLETE);
    for (id, request, line) in pending {
        let Some(source) = player_source(entities, global, frame, id, world) else {
            continue;
        };
        if waits || event {
            let found = (!waits).then(|| global.systems.commands().suggest(&line, &source));
            // Dropped unanswered only while the server stops.
            let job = move || {
                let global = source.global();
                let found =
                    found.unwrap_or_else(|| global.systems.commands().suggest(&line, &source));
                answer_suggestion(&global, &source, request, &line, found);
            };
            frame.run_in_background(Box::new(job));
            continue;
        }
        let found = global.systems.commands().suggest(&line, &source);
        answer_suggestion(global, &source, request, &line, found);
    }
}

/// Sends the suggestions `found` for one request of a player, after `TAB_COMPLETE`.
fn answer_suggestion(
    global: &Parts<'_>,
    source: &CommandSource,
    request: i32,
    line: &str,
    mut suggestions: hybrid_command::Suggestions,
) {
    let SourceKind::Player { sink, uuid, .. } = &source.kind else {
        return;
    };
    let max = global.systems.commands().limits().max_suggestions;
    let texts: Vec<&str> = suggestions
        .list
        .iter()
        .take(max)
        .map(|s| s.text.as_str())
        .collect();
    let mut start = u32::try_from(suggestions.start).unwrap_or(0);
    match source.frame.tab_complete(*uuid, line, &mut start, &texts) {
        None | Some(Ok(None)) => {}
        Some(Err(())) => return,
        Some(Ok(Some(json))) => {
            let start = usize::try_from(start)
                .ok()
                .filter(|&s| line.is_char_boundary(s))
                .unwrap_or(line.len());
            suggestions = plugin_suggestions(&json, start, line.len());
        }
    }
    sink.send(&suggestions.to_packet(request, line, max));
}

/// The suggestions a `TAB_COMPLETE` handler set: a JSON array of strings or of
/// `{"text", "tooltip"}`, replacing `start..end`.
fn plugin_suggestions(json: &str, start: usize, end: usize) -> hybrid_command::Suggestions {
    let entries = serde_json::from_str::<serde_json::Value>(json).unwrap_or_default();
    let list = entries
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let (text, tooltip) = match e {
                serde_json::Value::String(t) => (t.clone(), None),
                serde_json::Value::Object(o) => (
                    o.get("text")?.as_str()?.to_owned(),
                    o.get("tooltip")
                        .map(hybrid_protocol::text::Component::from_json),
                ),
                _ => return None,
            };
            Some(hybrid_command::Suggestion {
                start,
                end,
                text,
                tooltip,
                int: None,
            })
        })
        .collect();
    hybrid_command::Suggestions { start, end, list }
}
