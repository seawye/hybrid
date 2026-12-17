//! `commands.grant`/`revoke` for plugins: grants the host answers before the permission
//! provider. A change sends the player its command tree again and fires
//! `PERMISSIONS_CHANGED` on the global owner.

use hybrid_abi::Uuid;
use hybrid_abi::events::permission_change;
use hybrid_plugin_host::EndedGrant;
use hybrid_plugin_host::api::{Error, Result};

use crate::PluginFrame;

/// The longest permission node in bytes.
const MAX_NODE: usize = 256;

/// A plugin's grant for an online player; its handle.
pub(super) fn grant(
    global: &dyn PluginFrame,
    plugin: &str,
    player: Uuid,
    node: &str,
    value: bool,
    ticks: u32,
) -> Result<u64> {
    if node.is_empty() || node.len() > MAX_NODE {
        return Err(Error::invalid("a permission node has 1 to 256 bytes"));
    }
    let player = player.to_u128();
    if global
        .parts()
        .roster
        .players
        .connection(crate::player_list::Uuid(player))
        .is_none()
    {
        return Err(Error::not_found("the player is offline"));
    }
    let now = global
        .parts()
        .ticking
        .tick_times
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .ticks();
    let until = (ticks > 0).then(|| now.saturating_add(u64::from(ticks)));
    let id = global
        .plugin()
        .plugins
        .grant_permission(plugin, player, node, value, until);
    changed(
        global,
        &[(player, node.to_owned())],
        permission_change::GRANTED,
    );
    Ok(id)
}

/// Ends a plugin's grant.
pub(super) fn revoke(global: &dyn PluginFrame, plugin: &str, grant: u64) -> Result<()> {
    let ended = global
        .plugin()
        .plugins
        .revoke_permission(plugin, grant)
        .ok_or_else(|| Error::not_found("no such grant of the plugin"))?;
    changed(global, &[ended], permission_change::REVOKED);
    Ok(())
}

/// The grants that ran out by server tick `tick` end (one atomic load while there are none).
pub fn expire(global: &dyn PluginFrame, tick: u64) {
    let ended = global.plugin().plugins.expire_permissions(tick);
    if !ended.is_empty() {
        changed(global, &ended, permission_change::EXPIRED);
    }
}

/// A disabled plugin's grants end.
pub(super) fn plugin_disabled(global: &dyn PluginFrame, plugin: &str) {
    let ended = global.plugin().plugins.drop_plugin_grants(plugin);
    if !ended.is_empty() {
        changed(global, &ended, permission_change::REVOKED);
    }
}

/// The players of `ended` get their command trees again; `PERMISSIONS_CHANGED` fires for each
/// on the global owner.
fn changed(global: &dyn PluginFrame, ended: &[EndedGrant], change: u32) {
    let mut players: Vec<u128> = ended.iter().map(|(p, _)| *p).collect();
    players.sort_unstable();
    players.dedup();
    for &player in &players {
        hybrid_command_exec::permissions_changed(&global.parts(), global, player);
    }
    if !global
        .plugin()
        .plugins
        .wants(hybrid_abi::events::event::PERMISSIONS_CHANGED)
    {
        return;
    }
    let ended = ended.to_vec();
    global.queue_global(Box::new(move |global| {
        for (player, node) in &ended {
            global
                .plugin()
                .plugins
                .permissions_changed(*player, node, change);
        }
    }));
}
