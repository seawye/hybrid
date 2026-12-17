//! Recipes added at runtime (plugin recipes): merged into a load of the packs' recipes, checked
//! on their own, and swapped into the game data.

use std::sync::Arc;

use serde_json::Value;

use super::{Recipes, TransmuteResult};
use crate::GameData;

/// Adds plugin recipes to the parsed recipe files; a plugin recipe never replaces one of the
/// data packs.
pub(super) fn add_extra(parsed: &mut Vec<(String, Value)>, extra: &[(String, Value)]) {
    // Removals a plugin asked for (`null`): one recipe of the packs, or all of them (`*`).
    for (id, _) in extra.iter().filter(|(_, j)| j.is_null()) {
        if id == "*" {
            parsed.clear();
        } else {
            parsed.retain(|(own, _)| own != id);
        }
    }
    let extra = extra.iter().filter(|(_, j)| !j.is_null());
    let known: std::collections::HashSet<String> =
        parsed.iter().map(|(id, _)| id.clone()).collect();
    for (id, json) in extra {
        if known.contains(id) {
            log::warn!("plugin recipe {id}: a data pack recipe has this id");
        } else {
            parsed.push((id.clone(), json.clone()));
        }
    }
}

impl Recipes {
    /// Loads every recipe of the packs in `roots` (later packs override earlier ones).
    /// `tag` resolves an item tag id (without `#`) to item ids.
    #[inline]
    pub fn load(roots: &[std::path::PathBuf], tag: &dyn Fn(&str) -> Option<Vec<u16>>) -> Recipes {
        Recipes::load_with(roots, tag, &[])
    }

    /// Whether a recipe file loads, as [`Recipes::load`] reads it; the reason when it does not.
    #[inline]
    pub fn check(
        id: &str,
        json: &Value,
        tag: &dyn Fn(&str) -> Option<Vec<u16>>,
    ) -> Result<(), String> {
        Recipes::default().add(id, json, tag)
    }

    /// Whether a recipe of this id is loaded.
    #[inline]
    pub fn contains(&self, id: &str) -> bool {
        self.info.contains_key(id)
    }
}

impl TransmuteResult {
    /// The item the input turns into (`None`: the input's item).
    #[inline]
    pub fn item(&self) -> Option<u16> {
        self.item
    }

    /// The count of the result.
    #[inline]
    pub fn count(&self) -> i32 {
        self.count
    }
}

impl GameData {
    /// The same data with other recipes (plugin recipes added or removed); the other tables
    /// are shared.
    #[must_use]
    #[inline]
    pub fn with_recipes(&self, recipes: Arc<Recipes>) -> GameData {
        GameData {
            recipes,
            ..self.clone()
        }
    }
}
