//! The `sessions.jsonl` line of a recorded session that is not replayed at all: only Bedrock
//! players (`bedrock-only`) or recorded under another Minecraft version without a registered
//! adapter (`version-mismatch`).

use std::path::Path;

/// The text of a session of Bedrock players alone.
pub(super) fn bedrock_text(bedrock: &[String]) -> String {
    format!(
        "not replayed: only Bedrock players ({}), not compared with Java Vanilla",
        bedrock.join(", ")
    )
}

/// Its line (without the newline): one segment from the start, `result` and `text`.
pub(super) fn line(dir: &Path, base: &str, result: &str, text: &str, bedrock: &[String]) -> String {
    serde_json::json!({
        "session": dir.display().to_string(),
        "scenario": base,
        "segment": 0,
        "start": 0,
        "end": null,
        "resyncs": 0,
        "result": result,
        "divergence_tick": null,
        "signature": null,
        "text": text,
        "bedrock_players": bedrock,
    })
    .to_string()
}
