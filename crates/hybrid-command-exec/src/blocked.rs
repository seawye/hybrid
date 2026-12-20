//! `commands.blocked`: commands nobody may run. A blocked node needs a permission level above
//! the owner level 4 ([`BLOCKED_LEVEL`]), so no player, operator, command block, function or
//! console line meets it, and it is left out of the command tree players get. Only the `admin`
//! source of the control socket runs at that level.

use hybrid_command::tree::{NodeId, Requirement};

use super::CommandDispatcher;

/// The permission level of blocked commands and of the control socket's `admin` source.
pub const BLOCKED_LEVEL: u8 = 5;

/// `hybrid` and `soul` are trees of their own: an entry for one is meant for both.
const HYBRID: [&str; 2] = ["hybrid", "soul"];

/// A command's name without its namespace (`minecraft:stop` → `stop`).
fn base_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, base)| base)
}

/// Whether the top-level name `name` is the command `wanted` of an entry.
fn same_command(name: &str, wanted: &str) -> bool {
    let name = base_name(name);
    let wanted = base_name(wanted);
    name == wanted || (HYBRID.contains(&name) && HYBRID.contains(&wanted))
}

/// Blocks the commands of `entries` (`"stop"`, `"hybrid backup"`) in the tree.
pub fn block(d: &mut CommandDispatcher, entries: &[String]) {
    let blocked = Requirement {
        level: BLOCKED_LEVEL,
        permission: None,
        node_decides: false,
    };
    let root = CommandDispatcher::ROOT;
    let commands: Vec<NodeId> = d.node(root).map(|n| n.children.clone()).unwrap_or_default();
    for entry in entries {
        let mut words = entry.split_whitespace();
        let Some(command) = words.next() else {
            continue;
        };
        let path: Vec<&str> = words.collect();
        for &top in &commands {
            if !d.node(top).is_some_and(|n| same_command(n.name(), command)) {
                continue;
            }
            let node = path.iter().try_fold(top, |node, word| d.child(node, word));
            if let Some(node) = node {
                d.set_requirement(node, blocked);
            }
        }
    }
}

/// The entry of `entries` that blocks the command line `line` (without the slash), or `None`.
pub fn blocked_by<'a>(line: &str, entries: &'a [String]) -> Option<&'a str> {
    let words: Vec<&str> = line
        .trim()
        .trim_start_matches('/')
        .split_whitespace()
        .collect();
    let (command, rest) = words.split_first()?;
    entries.iter().map(String::as_str).find(|entry| {
        let mut wanted = entry.split_whitespace();
        wanted.next().is_some_and(|w| same_command(command, w)) && {
            let path: Vec<&str> = wanted.collect();
            path.len() <= rest.len() && path.iter().zip(rest).all(|(a, b)| a == b)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Source(u8);

    impl hybrid_command::Source for Source {
        fn permission_level(&self) -> u8 {
            self.0
        }

        fn online_player_names(&self) -> Vec<String> {
            Vec::new()
        }
    }

    fn entries() -> Vec<String> {
        ["stop", "save-off", "hybrid backup", "soul pregen"]
            .map(str::to_owned)
            .to_vec()
    }

    fn dispatcher(blocked: &[String]) -> CommandDispatcher {
        let mut config = hybrid_config::Config::from_parts(
            hybrid_config::ServerProperties::default(),
            hybrid_config::toml::Table::new(),
            &hybrid_config::EnvOverrides::default(),
        )
        .expect("default configuration");
        config.server.commands.bukkit_commands = false;
        config.server.commands.blocked = blocked.to_vec();
        config.server.debug.session_recording = true;
        super::super::build_dispatcher(hybrid_command::limits::Limits::default(), &config)
    }

    #[test]
    fn blocked_commands_need_the_admin_level() {
        let d = dispatcher(&entries());
        let (console, admin) = (Source(4), Source(BLOCKED_LEVEL));
        for line in [
            "stop",
            "minecraft:stop",
            "save-off",
            "hybrid backup",
            "soul backup",
            "hybrid pregen status",
        ] {
            assert!(d.parse_command(line, &console).is_err(), "{line} runs");
        }
        for line in ["stop", "save-off", "hybrid backup"] {
            assert!(
                d.parse_command(line, &admin).is_ok(),
                "{line} fails for the admin"
            );
        }
        for line in [
            "save-on",
            "time set day",
            "hybrid status",
            "soul session mark odd",
        ] {
            assert!(d.parse_command(line, &console).is_ok(), "{line} blocked");
        }
        let open = dispatcher(&[]);
        assert!(open.parse_command("stop", &console).is_ok());
        assert!(open.parse_command("hybrid backup", &console).is_ok());
    }

    #[test]
    fn finds_the_entry_of_a_line() {
        let entries = entries();
        assert_eq!(blocked_by("/minecraft:stop", &entries), Some("stop"));
        assert_eq!(
            blocked_by("soul backup list", &entries),
            Some("hybrid backup")
        );
        assert_eq!(
            blocked_by("hybrid pregen start", &entries),
            Some("soul pregen")
        );
        assert_eq!(blocked_by("hybrid status", &entries), None);
        assert_eq!(blocked_by("stopwatch create a", &entries), None);
        assert_eq!(blocked_by("", &entries), None);
    }
}
