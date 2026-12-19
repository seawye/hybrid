//! The `Debug` impls for the plugin bridge's public handles.

use crate::{Hooks, LevelView, PluginWorld, Services};

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services")
            .field("dir", &self.dir)
            .field("level_name", &self.level_name)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for LevelView<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LevelView")
            .field("world", &self.id)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for PluginWorld<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginWorld")
            .field("world", &self.0.id())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Hooks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hooks")
            .field("world", &self.world)
            .finish_non_exhaustive()
    }
}
