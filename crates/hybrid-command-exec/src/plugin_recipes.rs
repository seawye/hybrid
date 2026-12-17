//! The recipes plugins add (`hybrid.recipes`): kept with the data packs and loaded with
//! their recipes. Rebuilding the recipes when they change is the server's.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;

/// The plugin recipes and the state of their rebuild.
#[derive(Debug, Default)]
pub struct PluginRecipes {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    /// Recipe file JSON by recipe id (`<plugin-id>:<name>`).
    recipes: BTreeMap<String, Value>,
    /// Every id a plugin added since the start: the loaded recipes may still hold one after
    /// its removal until the rebuild, which must not count as a data pack recipe.
    added: std::collections::BTreeSet<String>,
    /// The data packs' recipes plugins removed (`removeRecipe`).
    removed: std::collections::BTreeSet<String>,
    /// A plugin removed every data pack recipe (`clearRecipes`).
    cleared: bool,
    /// A change waits for the rebuild.
    dirty: bool,
    /// A builder runs.
    building: bool,
}

impl PluginRecipes {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every plugin recipe, for a load of the recipes.
    pub fn snapshot(&self) -> Vec<(String, Value)> {
        self.lock().extra()
    }

    /// Whether a plugin added a recipe of this id.
    pub fn contains(&self, id: &str) -> bool {
        self.lock().recipes.contains_key(id)
    }

    /// Whether a removal is already effective, even when the loaded recipes still include it.
    pub fn is_removed(&self, id: &str) -> bool {
        self.lock().is_removed(id)
    }

    /// Take one snapshot before calling a plugin's list sink, which may change the recipes.
    pub fn visible<'a>(&self, ids: impl Iterator<Item = &'a String>) -> Vec<&'a String> {
        let inner = self.lock();
        ids.filter(|id| !inner.is_removed(id)).collect()
    }

    /// Whether a plugin ever added a recipe of this id (also one it removed since).
    pub fn ever_added(&self, id: &str) -> bool {
        self.lock().added.contains(id)
    }

    /// Adds a recipe; false when one of this id exists.
    pub fn insert(&self, id: String, json: Value) -> bool {
        let mut inner = self.lock();
        if inner.recipes.contains_key(&id) {
            return false;
        }
        inner.added.insert(id.clone());
        inner.recipes.insert(id, json);
        true
    }

    /// Removes a recipe; false when there is none of this id.
    pub fn remove(&self, id: &str) -> bool {
        self.lock().recipes.remove(id).is_some()
    }

    /// Removes every recipe of a namespace (a plugin that was disabled); whether there were any.
    pub fn remove_namespace(&self, namespace: &str) -> bool {
        let prefix = format!("{namespace}:");
        let mut inner = self.lock();
        let before = inner.recipes.len();
        inner.recipes.retain(|id, _| !id.starts_with(&prefix));
        inner.recipes.len() != before
    }

    /// Marks a change; true when the caller starts the builder (none runs yet).
    pub fn start(&self) -> bool {
        let mut inner = self.lock();
        inner.dirty = true;
        !std::mem::replace(&mut inner.building, true)
    }

    /// The recipes to build when a change waits; `None` ends the builder.
    pub fn next(&self) -> Option<Vec<(String, Value)>> {
        let mut inner = self.lock();
        if !std::mem::take(&mut inner.dirty) {
            inner.building = false;
            return None;
        }
        Some(inner.extra())
    }

    /// Removes a data pack recipe until the server stops; false when it was removed before.
    pub fn remove_data_pack(&self, id: &str) -> bool {
        let mut inner = self.lock();
        !inner.cleared && inner.removed.insert(id.to_owned())
    }

    /// Removes every recipe, the data packs' and the plugins' (`clearRecipes`).
    pub fn clear(&self) {
        let mut inner = self.lock();
        inner.recipes.clear();
        inner.removed.clear();
        inner.cleared = true;
    }
}

impl Inner {
    fn is_removed(&self, id: &str) -> bool {
        !self.recipes.contains_key(id)
            && (self.cleared || self.removed.contains(id) || self.added.contains(id))
    }

    /// What a load of the recipes adds to the packs': the removals as `null` (`*` for all),
    /// then the plugin recipes.
    fn extra(&self) -> Vec<(String, Value)> {
        let cleared = self.cleared.then(|| ("*".to_owned(), Value::Null));
        cleared
            .into_iter()
            .chain(self.removed.iter().map(|id| (id.clone(), Value::Null)))
            .chain(
                self.recipes
                    .iter()
                    .map(|(id, json)| (id.clone(), json.clone())),
            )
            .collect()
    }
}
