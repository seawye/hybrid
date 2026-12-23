//! How much of the plugin API a server serves, as data: every function has a [`Tier`].
//!
//! A host fills every slot of every table it hands out, but it may answer
//! [`status::UNSUPPORTED`](crate::status::UNSUPPORTED) from any function it does not offer.
//! The tiers say what plugins can expect: [`Tier::Core`] is what a host serves for plugins to
//! start at all, [`Tier::Common`] the rest of the Vanilla game, [`Tier::Extension`] what only
//! some servers have (Hybrid's operator tools, Bedrock players, child processes, chunk
//! captures). The C header and the host guide show them; the conformance plugin reports a
//! server's answers per tier.

/// How much of the plugin API a function belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// What a host serves for plugins to start: the plugin's data and configuration, its
    /// lifecycle, server facts, events, commands, scheduling, worlds and players.
    Core,
    /// The rest of the Vanilla game: entities, blocks, chunks, items, inventories and the
    /// other areas of the game.
    Common,
    /// What only some servers offer; a host may answer `UNSUPPORTED` without plugins of the
    /// other tiers noticing.
    Extension,
}

impl Tier {
    /// The tier's name: `core`, `common` or `extension`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Common => "common",
            Self::Extension => "extension",
        }
    }
}

/// The interfaces of [`Tier::Core`].
const CORE: &[&str] = &[
    "hybrid.lifecycle",
    "hybrid.data",
    "hybrid.events",
    "hybrid.commands",
    "hybrid.scheduler",
    "hybrid.server",
    "hybrid.worlds",
    "hybrid.players",
];

/// The interfaces of [`Tier::Extension`].
const EXTENSION: &[&str] = &[
    "hybrid.hosting",
    "hybrid.bedrock",
    "hybrid.trim",
    "hybrid.audio",
];

/// The functions of [`Tier::Extension`] in interfaces of the other tiers.
const EXTENSION_FUNCTIONS: &[(&str, &[&str])] = &[
    (
        "hybrid.server",
        &[
            "maintenance",
            "set_maintenance",
            "schedule_restart",
            "cancel_restart",
            "start_backup",
            "start_pregen",
            "cancel_pregen",
        ],
    ),
    ("hybrid.data", &["server_rule"]),
    ("hybrid.events", &["take_stages", "fire_voice", "set_armed"]),
    ("hybrid.players", &["client"]),
    (
        "hybrid.chunks",
        &[
            "capture",
            "capture_nbt",
            "capture_queued",
            "release_capture",
            "read_queued",
            "write_queued",
        ],
    ),
];

/// The tier of interface `name` (e.g. `hybrid.players`): the tier of its functions unless
/// [`function`] says otherwise.
#[must_use]
pub fn interface(name: &str) -> Tier {
    if CORE.contains(&name) {
        Tier::Core
    } else if EXTENSION.contains(&name) {
        Tier::Extension
    } else {
        Tier::Common
    }
}

/// The tier of function `function` of interface `interface`.
#[must_use]
pub fn function(interface: &str, function: &str) -> Tier {
    let extension = EXTENSION_FUNCTIONS
        .iter()
        .any(|(i, fns)| *i == interface && fns.contains(&function));
    if extension {
        Tier::Extension
    } else {
        self::interface(interface)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;

    /// Every name in the lists is an interface or a function of the definition.
    #[test]
    fn names_exist() {
        let interfaces = || crate::UNITS.iter().flat_map(|(_, u)| u.interfaces);
        for name in CORE.iter().chain(EXTENSION) {
            assert!(
                interfaces().any(|i| i.name == *name),
                "{name} is no interface"
            );
        }
        for (name, fns) in EXTENSION_FUNCTIONS {
            let i = interfaces()
                .find(|i| i.name == *name)
                .unwrap_or_else(|| panic!("{name} is no interface"));
            for f in *fns {
                assert!(
                    i.functions.iter().any(|g| g.name == *f),
                    "{name}.{f} is no function"
                );
            }
        }
    }
}
