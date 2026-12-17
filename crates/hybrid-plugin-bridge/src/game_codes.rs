//! The plugin ABI's numbers of the game's hook events. The game numbers its event kinds
//! ([`EventKind`]) and the codes of its events ([`hybrid_game::hooks::codes`]) itself; both
//! keep the ABI's values (`hybrid_abi::events::event` and the ABI's code groups of the same
//! names), so the bridge passes them through unchanged. The test below fails as soon as the two
//! numberings drift apart; should they ever have to, this module maps them instead.

use hybrid_game::hooks::EventKind;

/// The ABI event kind (`hybrid_abi::events::event`) of a game event kind.
#[inline]
pub const fn abi_kind(kind: EventKind) -> u32 {
    kind.code()
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use hybrid_game::hooks::{EventKind, codes};

    use super::abi_kind;

    /// Every constant of the ABI (`group::NAME`) with its values (one per unit declaring it).
    fn abi_consts() -> HashMap<&'static str, Vec<i64>> {
        let mut all: HashMap<&'static str, Vec<i64>> = HashMap::new();
        for (_, unit) in hybrid_abi::UNITS {
            for c in unit.consts {
                all.entry(c.name).or_default().push(c.value);
            }
        }
        all
    }

    /// `BlockBreak` as `BLOCK_BREAK`.
    fn screaming(camel: &str) -> String {
        let mut out = String::new();
        for (i, c) in camel.chars().enumerate() {
            if c.is_ascii_uppercase() && i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_uppercase());
        }
        out
    }

    /// Whether the ABI declares `name` with `value` (and nowhere with another value).
    fn declared(abi: &HashMap<&str, Vec<i64>>, name: &str, value: u32) -> Result<(), String> {
        match abi.get(name) {
            None => Err(format!("{name}: not in the ABI")),
            Some(values) if values.iter().any(|&v| v != i64::from(value)) => {
                Err(format!("{name}: game {value:#x}, ABI {values:x?}"))
            }
            Some(_) => Ok(()),
        }
    }

    #[test]
    fn game_event_kinds_keep_the_abi_numbers() {
        let abi = abi_consts();
        let mut seen = HashSet::new();
        let mut wrong = Vec::new();
        for &kind in EventKind::ALL {
            assert!(seen.insert(abi_kind(kind)), "{kind:?}: value twice");
            let name = format!("event::{}", screaming(&format!("{kind:?}")));
            wrong.extend(declared(&abi, &name, abi_kind(kind)).err());
        }
        assert!(
            wrong.is_empty(),
            "game event kinds differ from the ABI: {wrong:#?}"
        );
    }

    #[test]
    fn game_codes_keep_the_abi_numbers() {
        let abi = abi_consts();
        let mut seen = HashSet::new();
        let mut wrong = Vec::new();
        for &(group, name, value) in codes::ALL {
            assert!(
                seen.insert((group, value)),
                "{group}::{name}: value twice in its group"
            );
            wrong.extend(declared(&abi, &format!("{group}::{name}"), value).err());
        }
        assert!(
            wrong.is_empty(),
            "game codes differ from the ABI: {wrong:#?}"
        );
    }
}
