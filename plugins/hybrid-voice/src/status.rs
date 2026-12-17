//! `/voice [status]`: whether the voice chat runs, on which port, and who has the mod, who is
//! connected, muted or in which group.

use std::fmt::Write as _;

use crate::State;
use crate::voice::VoiceStatus;

/// A text for `MiniMessage` markup: `<` escaped.
fn escape(text: &str) -> String {
    text.replace('<', "\\<")
}

fn field(name: &str, value: &str) -> String {
    format!("<gray>{name}: </gray>{value}")
}

/// The lines `/voice status` shows (`MiniMessage` markup).
pub(crate) fn lines(state: &State) -> Vec<String> {
    let mut lines = vec!["<gold><bold>Voice chat</bold></gold>".to_owned()];
    match state {
        State::Running(voice) => lines.extend(running(&voice.status())),
        State::Off(why) => {
            lines.push(field("State", "<red>not running</red>"));
            lines.push(format!(" <white>{}</white>", escape(why)));
        }
        State::Stopped => lines.push(field("State", "<yellow>off</yellow>")),
    }
    lines
}

/// The lines of a running voice chat.
fn running(s: &VoiceStatus) -> Vec<String> {
    let with_mod = s.players.iter().filter(|p| p.has_mod).count();
    let connected = s.players.iter().filter(|p| p.connected).count();
    let mut lines = vec![
        field("State", &format!("<green>on, UDP port {}</green>", s.port)),
        field(
            "Players",
            &format!(
                "<white>{connected} connected, {with_mod} with the mod, {} online</white>",
                s.players.len()
            ),
        ),
        field(
            "Traffic",
            &format!(
                "<white>{} packets in, {} out ({:.1} MB), {} group{}</white>",
                s.packets_in,
                s.packets_out,
                mega(s.bytes_out),
                s.groups,
                if s.groups == 1 { "" } else { "s" }
            ),
        ),
    ];
    if with_mod == 0 {
        lines.push("<gray>Nobody has the Simple Voice Chat mod (2.6) yet.</gray>".to_owned());
    }
    for p in s.players.iter().filter(|p| p.has_mod) {
        let state = match (p.connected, p.disabled) {
            (true, false) => "<green>connected</green>",
            (true, true) => "<yellow>voice off</yellow>",
            (false, _) => "<red>not connected</red>",
        };
        let mut line = format!(" <aqua>{}</aqua> {state}", escape(&p.name));
        if let Some(group) = &p.group {
            let _ = write!(
                line,
                "<dark_gray> | </dark_gray><white>group {}</white>",
                escape(group)
            );
        }
        lines.push(line);
    }
    lines
}

#[allow(
    clippy::cast_precision_loss,
    clippy::as_conversions,
    reason = "a byte count shown with one decimal"
)]
fn mega(bytes: u64) -> f64 {
    bytes as f64 / 1_000_000.0
}
