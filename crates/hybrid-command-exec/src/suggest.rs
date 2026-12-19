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
    let event = frame.wants_event(hybrid_abi::events::event::TAB_COMPLETE)
        || frame.wants_event(hybrid_abi::events::event::PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS);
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

/// Sends the suggestions `found` for one request of a player, after `TAB_COMPLETE` and
/// `PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS`.
fn answer_suggestion(
    global: &Parts<'_>,
    source: &CommandSource,
    request: i32,
    line: &str,
    suggestions: hybrid_command::Suggestions,
) {
    let max = global.systems.commands().limits().max_suggestions;
    finalize_suggestion(max, source, request, line, suggestions);
}

/// Applies `TAB_COMPLETE` and `PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS` and sends the resulting
/// `CommandSuggestions` packet to the player's sink.
fn finalize_suggestion(
    max: usize,
    source: &CommandSource,
    request: i32,
    line: &str,
    mut suggestions: hybrid_command::Suggestions,
) {
    let SourceKind::Player { sink, uuid, .. } = &source.kind else {
        return;
    };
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
    let mut packet = suggestions.to_packet(request, line, max);
    if source
        .frame
        .wants_event(hybrid_abi::events::event::PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS)
    {
        let tooltips: Vec<Option<String>> = packet
            .suggestions
            .iter()
            .map(|s| {
                s.tooltip
                    .as_ref()
                    .map(hybrid_protocol::text::Component::to_json_string)
            })
            .collect();
        let entries: Vec<(&str, Option<&str>)> = packet
            .suggestions
            .iter()
            .zip(&tooltips)
            .map(|(s, t)| (s.text.as_str(), t.as_deref()))
            .collect();
        let mut start = u32::try_from(packet.start).unwrap_or(0);
        let mut length = u32::try_from(packet.length).unwrap_or(0);
        match source.frame.async_player_send_suggestions(
            *uuid,
            line,
            &mut start,
            &mut length,
            &entries,
        ) {
            None => {}
            Some(Err(())) => return,
            Some(Ok(replaced)) => {
                packet.start = i32::try_from(start).unwrap_or(i32::MAX);
                packet.length = i32::try_from(length).unwrap_or(i32::MAX);
                if let Some(json) = replaced {
                    packet.suggestions = parse_wire_suggestions(&json, max);
                }
            }
        }
    }
    sink.send(&packet);
}

/// Parses plugin suggestion JSON (`["str", ...]` or `[{"text": ..., "tooltip": ...}]`).
fn parse_suggestion_entries(
    json: &str,
) -> impl Iterator<Item = (String, Option<hybrid_protocol::text::Component>)> {
    let entries = serde_json::from_str::<serde_json::Value>(json).unwrap_or_default();
    let list = entries.as_array().cloned().unwrap_or_default();
    list.into_iter().filter_map(|e| match e {
        serde_json::Value::String(t) => Some((t, None)),
        serde_json::Value::Object(o) => {
            let text = o.get("text")?.as_str()?.to_owned();
            let tooltip = o
                .get("tooltip")
                .filter(|t| !t.is_null() && t.as_str() != Some(""))
                .map(hybrid_protocol::text::Component::from_json);
            Some((text, tooltip))
        }
        _ => None,
    })
}

fn parse_wire_suggestions(
    json: &str,
    max: usize,
) -> Vec<hybrid_protocol::packets::play::clientbound::Suggestion> {
    parse_suggestion_entries(json)
        .take(max)
        .map(
            |(text, tooltip)| hybrid_protocol::packets::play::clientbound::Suggestion {
                text,
                tooltip,
            },
        )
        .collect()
}

/// The suggestions a `TAB_COMPLETE` handler set: a JSON array of strings or of
/// `{"text", "tooltip"}`, replacing `start..end`.
fn plugin_suggestions(json: &str, start: usize, end: usize) -> hybrid_command::Suggestions {
    let list = parse_suggestion_entries(json)
        .map(|(text, tooltip)| hybrid_command::Suggestion {
            start,
            end,
            text,
            tooltip,
            int: None,
        })
        .collect();
    hybrid_command::Suggestions { start, end, list }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::sync::{Arc, Mutex};

    use hybrid_base::Vec3;
    use hybrid_command::error::CommandError;
    use hybrid_command::{Parsed, SuggestionsBuilder};
    use hybrid_game::entities::Entities;
    use hybrid_game::level::Level;
    use hybrid_game::player::PacketSink;
    use hybrid_nbt::Compound;
    use hybrid_protocol::SharedPacket;
    use hybrid_protocol::packets::play::clientbound::{
        CommandSuggestions, Suggestion as WireSuggestion,
    };
    use hybrid_protocol::text::Component;
    use hybrid_world::entity::EntityId;

    use super::*;
    use crate::frame::{CommandFrame, SurvivalAction, UnknownCommand};

    struct RecordingSink(Mutex<Vec<Vec<u8>>>);

    impl RecordingSink {
        fn bodies(&self) -> Vec<Vec<u8>> {
            self.0.lock().unwrap().clone()
        }
    }

    impl PacketSink for RecordingSink {
        fn send_body(&self, body: Vec<u8>) -> bool {
            self.0.lock().unwrap().push(body);
            true
        }
        fn send_shared(&self, _: &Arc<SharedPacket>) -> bool {
            false
        }
        fn close(&self) {}
        fn is_closed(&self) -> bool {
            false
        }
        fn latency_ms(&self) -> u32 {
            0
        }
    }

    enum SuggestAction {
        Cancel,
        Replace(u32, u32, Option<String>),
    }

    struct MockFrame(SuggestAction);

    impl CommandFrame for MockFrame {
        fn parts(&self) -> Parts<'_> {
            panic!("unused in suggest test")
        }
        fn arc(&self) -> Arc<dyn CommandFrame> {
            panic!("unused in suggest test")
        }
        fn queue_in_world(&self, _: WorldId, _: crate::frame::WorldTask) -> bool {
            false
        }
        fn save_all(&self, _: bool, _: Box<dyn FnOnce(bool) + Send>) -> bool {
            false
        }
        fn stop(&self) {}
        fn take_entity(
            &self,
            _: &mut Level,
            _: EntityId,
            _: Vec3,
            _: f32,
            _: f32,
        ) -> Option<Compound> {
            None
        }
        fn load_moved(&self, _: &mut Level, _: Compound) {}
        fn english(&self, _: &Component) -> String {
            String::new()
        }
        fn console_text(&self, _: &Component) -> String {
            String::new()
        }
        fn broadcasts_to_ops(&self, _: &SourceKind) -> bool {
            false
        }
        fn broadcast_chat(
            &self,
            _: &hybrid_game::player::ChatMessage,
            _: &hybrid_protocol::chat::ChatTypeBound,
            _: &str,
        ) {
        }
        fn broadcast_border(&self, _: &Entities, _: &Arc<SharedPacket>) {}
        fn wants_event(&self, kind: u32) -> bool {
            kind == hybrid_abi::events::event::PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS
        }
        fn fire_event(&self, _: WorldId, _: &mut hybrid_game::hooks::Event) {}
        fn game_mode_change(
            &self,
            _: u128,
            _: hybrid_config::GameMode,
            _: hybrid_config::GameMode,
        ) -> bool {
            true
        }
        fn player_kick(&self, _: WorldId, _: u128, _: Component) -> Option<Component> {
            None
        }
        fn unknown_command(&self, _: Option<u128>, _: &str, _: &Component) -> UnknownCommand {
            UnknownCommand::Vanilla
        }
        fn server_command<'a>(&self, _: u32, _: &str, command: &'a str) -> Option<Cow<'a, str>> {
            Some(Cow::Borrowed(command))
        }
        fn player_command(
            &self,
            _: &Level,
            _: WorldId,
            _: u128,
            _: &str,
            _command: &str,
        ) -> hybrid_plugin_host::TextDecision {
            hybrid_plugin_host::TextDecision::default()
        }
        fn plugin_command(
            &self,
            _: &Level,
            _: WorldId,
            _: u32,
            _: &hybrid_plugin_host::Sender,
            _: &str,
            _: &[hybrid_plugin_host::Arg],
        ) -> Option<i32> {
            None
        }
        fn has_permission(
            &self,
            _: u128,
            _: &str,
            _: bool,
            _: Option<hybrid_plugin_host::Location>,
        ) -> bool {
            false
        }
        fn permission_answer(
            &self,
            _: u128,
            _: &str,
            _: bool,
            _: Option<hybrid_plugin_host::Location>,
        ) -> Option<bool> {
            None
        }
        fn async_suggestions(&self) -> bool {
            false
        }
        fn run_in_background(&self, job: Box<dyn FnOnce() + Send>) {
            job();
        }
        fn tab_complete(
            &self,
            _: u128,
            _: &str,
            _: &mut u32,
            _: &[&str],
        ) -> Option<Result<Option<String>, ()>> {
            None
        }
        fn async_player_send_suggestions(
            &self,
            _: u128,
            _: &str,
            start: &mut u32,
            length: &mut u32,
            _: &[(&str, Option<&str>)],
        ) -> Option<Result<Option<String>, ()>> {
            match &self.0 {
                SuggestAction::Cancel => Some(Err(())),
                SuggestAction::Replace(s, l, json) => {
                    *start = *s;
                    *length = *l;
                    Some(Ok(json.clone()))
                }
            }
        }
        fn record_command(&self, _: &str, _: &str) {}
        fn count_intervention(&self) {}
        fn run_server_command(
            &self,
            _: &Parsed<crate::syntax::CommandId>,
            _: &CommandSource,
            _: &mut crate::Env<'_>,
        ) -> Result<i32, CommandError> {
            Err(CommandError::new("unknown", vec![]))
        }
        fn suggest_server(
            &self,
            _: &str,
            _: &CommandSource,
            _: &hybrid_command::Args,
            _: &mut SuggestionsBuilder<'_>,
        ) -> bool {
            false
        }
        fn reload_packs(&self, _: &[String], _: &CommandSource, _: u32) {}
        fn with_survival(&self, _: &mut Level, _: &str, _: SurvivalAction<'_>) {}
        fn hurt_player(
            &self,
            _: &mut Level,
            _: &str,
            _: EntityId,
            _: hybrid_game::survival::DamageSource,
            _: f32,
        ) -> bool {
            false
        }
        fn kill_player(&self, _: &mut Level, _: &str, _: EntityId) {}
        fn settle_advancements(&self, _: &mut crate::Env<'_>, _: &str) {}
        fn grant_rewards(&self, _: &mut crate::Env<'_>, _: EntityId) {}
        fn loot(&self) -> &dyn hybrid_game::loot::LootAccess {
            panic!("unused in suggest test")
        }
        fn loot_access(&self) -> Arc<dyn hybrid_game::loot::LootAccess> {
            panic!("unused in suggest test")
        }
    }

    fn base_suggestions() -> hybrid_command::Suggestions {
        let mut b = SuggestionsBuilder::new("/ver ", 5);
        b.suggest("alpha");
        b.suggest_with("beta", Some(Component::text("initial")));
        b.build()
    }

    fn run_with(action: SuggestAction) -> Vec<Vec<u8>> {
        let sink = Arc::new(RecordingSink(Mutex::new(Vec::new())));
        let source = CommandSource::new(
            Arc::new(MockFrame(action)),
            SourceKind::Player {
                uuid: 42,
                name: "Tester".to_owned(),
                sink: sink.clone(),
            },
            0,
            WorldId(0),
            Vec3::ZERO,
            (0.0, 0.0),
            None,
        );
        finalize_suggestion(10, &source, 9, "/ver ", base_suggestions());
        sink.bodies()
    }

    #[test]
    fn async_suggestions_event_honors_cancel_replace_and_range() {
        assert_eq!(run_with(SuggestAction::Cancel), Vec::<Vec<u8>>::new());

        let replaced = run_with(SuggestAction::Replace(
            1,
            3,
            Some(r#"["one",{"text":"two","tooltip":{"text":"tip"}},{"text":"three","tooltip":null}]"#.to_owned()),
        ));
        assert_eq!(replaced.len(), 1);
        let expected = CommandSuggestions {
            id: 9,
            start: 1,
            length: 3,
            suggestions: vec![
                WireSuggestion {
                    text: "one".to_owned(),
                    tooltip: None,
                },
                WireSuggestion {
                    text: "two".to_owned(),
                    tooltip: Some(Component::text("tip")),
                },
                WireSuggestion {
                    text: "three".to_owned(),
                    tooltip: None,
                },
            ],
        };
        assert_eq!(replaced[0], hybrid_protocol::frame::encode_body(&expected));

        let shifted = run_with(SuggestAction::Replace(2, 4, None));
        assert_eq!(shifted.len(), 1);
        let expected_shifted = CommandSuggestions {
            id: 9,
            start: 2,
            length: 4,
            suggestions: vec![
                WireSuggestion {
                    text: "alpha".to_owned(),
                    tooltip: None,
                },
                WireSuggestion {
                    text: "beta".to_owned(),
                    tooltip: Some(Component::text("initial")),
                },
            ],
        };
        assert_eq!(
            shifted[0],
            hybrid_protocol::frame::encode_body(&expected_shifted)
        );
    }

    #[test]
    fn parse_wire_suggestions_caps_and_skips_null_tooltips() {
        let parsed = parse_wire_suggestions(
            r#"["a",{"text":"b","tooltip":""},{"text":"c","tooltip":null},"d"]"#,
            3,
        );
        assert_eq!(
            parsed,
            vec![
                WireSuggestion {
                    text: "a".to_owned(),
                    tooltip: None
                },
                WireSuggestion {
                    text: "b".to_owned(),
                    tooltip: None
                },
                WireSuggestion {
                    text: "c".to_owned(),
                    tooltip: None
                },
            ]
        );
    }
}
