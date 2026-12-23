//! What one child plugin (it runs in a sandbox) may keep in the host's tables, which every plugin
//! shares: its own memory limit does not cover them. Native plugins have no such limits.

use std::sync::atomic::Ordering;

use hybrid_abi::status;

use crate::Plugin;
use crate::api::{Error, Result, keys};

/// Permission nodes with a default.
const NODES: usize = 4096;
/// Permission grants that have not ended.
pub(crate) const GRANTS: usize = 4096;
/// Command trees until it is loaded again: a removed tree keeps its place.
const TREES: usize = 1024;
/// Names it brings into the table of keys.
pub(crate) const KEYS: u32 = 16_384;

/// `LIMIT` when a child plugin has `count` of `max` things already.
fn check(plugin: &Plugin, count: impl FnOnce() -> usize, max: usize, what: &str) -> Result<()> {
    if plugin.parent.is_some() && count() >= max {
        return Err(Error::new(
            status::LIMIT,
            format!("a sandboxed plugin has at most {max} {what}"),
        ));
    }
    Ok(())
}

/// Room for one more permission node.
pub(crate) fn node(plugin: &Plugin, count: impl FnOnce() -> usize) -> Result<()> {
    check(plugin, count, NODES, "permission nodes")
}

/// Room for one more command tree.
pub(crate) fn tree(plugin: &Plugin, count: impl FnOnce() -> usize) -> Result<()> {
    check(plugin, count, TREES, "commands, removed ones included")
}

/// Room for `name` in the table of keys.
pub(crate) fn key(plugin: &Plugin, name: &str) -> Result<()> {
    if plugin.parent.is_none() || keys::known(name) {
        return Ok(());
    }
    let brought = plugin.new_keys.fetch_add(1, Ordering::Relaxed) as usize;
    check(plugin, || brought, KEYS as usize, "keys of its own")
}
