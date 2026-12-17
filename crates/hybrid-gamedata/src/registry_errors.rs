//! Registry loading errors (`RegistryDataLoader`): an element of a reloadable registry (loot
//! tables, predicates, item modifiers, context providers, slot sources, advancements, recipes)
//! that fails to parse fails the whole load. `/reload` then keeps the previous data, and the
//! start stops (unless `--safeMode` loads only the Vanilla data pack).

use std::fmt::{self, Write as _};

/// An element of a registry that failed to load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementError {
    /// The registry, e.g. `minecraft:predicate`.
    pub registry: &'static str,
    /// The element's id.
    pub id: String,
    /// Why it failed.
    pub message: String,
}

impl ElementError {
    /// The error of the element `id` of `registry`.
    pub fn new(registry: &'static str, id: &str, message: impl Into<String>) -> ElementError {
        ElementError {
            registry,
            id: id.to_owned(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ElementError {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}: {}", self.registry, self.id, self.message)
    }
}

/// `RegistryDataLoader.printFullDetailsToLog`: the errors grouped by registry, both sorted,
/// as the lines after `Registry loading errors:`.
pub fn report(errors: &[ElementError]) -> String {
    let mut sorted: Vec<&ElementError> = errors.iter().collect();
    sorted.sort_by(|a, b| (a.registry, &a.id).cmp(&(b.registry, &b.id)));
    let mut out = String::new();
    let mut registry = None;
    for e in sorted {
        if registry != Some(e.registry) {
            let _ = writeln!(out, "> Errors in registry {}:", e.registry);
            registry = Some(e.registry);
        }
        let _ = writeln!(out, ">> Errors in element {}: {}", e.id, e.message);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_groups_by_registry() {
        let errors = [
            ElementError::new("minecraft:recipe", "a:r", "no result"),
            ElementError::new("minecraft:predicate", "a:z", "missing field type"),
            ElementError::new("minecraft:predicate", "a:b", "missing field type"),
        ];
        assert_eq!(
            report(&errors),
            "> Errors in registry minecraft:predicate:\n\
             >> Errors in element a:b: missing field type\n\
             >> Errors in element a:z: missing field type\n\
             > Errors in registry minecraft:recipe:\n\
             >> Errors in element a:r: no result\n"
        );
    }
}
