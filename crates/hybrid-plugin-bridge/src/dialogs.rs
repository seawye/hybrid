//! Dialogs for plugins (`hybrid.players` 1.2 `show_dialog` / `clear_dialog`), as
//! `/dialog show` and `/dialog clear` send them.

use hybrid_data::names;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::packets::play::clientbound::{ClearDialog, DialogRef, ShowDialog};
use hybrid_protocol::types::Nbt;

use super::PluginWorld;
use hybrid_data::registry::qualify;

/// Shows the player a registered dialog by id, or a dialog definition given as SNBT.
pub(super) fn show(w: &mut PluginWorld<'_>, player: u128, dialog: &str) -> Result<()> {
    let dialog = if dialog.trim_start().starts_with('{') {
        let tag = hybrid_nbt::snbt::parse(dialog)
            .map_err(|e| Error::invalid(format!("the dialog is no SNBT compound: {e}")))?;
        DialogRef::Direct(Nbt(Some(tag)))
    } else {
        let id = qualify(dialog);
        let index =
            w.1.parts()
                .world
                .registries
                .get(names::command_argument_type::DIALOG)
                .and_then(|entries| entries.iter().position(|e| *e == *id))
                .and_then(|i| i32::try_from(i).ok())
                .ok_or_else(|| Error::not_found("no such dialog"))?;
        DialogRef::Registered(index)
    };
    send(w, player, &ShowDialog { dialog })
}

/// Closes the player's dialog.
pub(super) fn clear(w: &mut PluginWorld<'_>, player: u128) -> Result<()> {
    send(w, player, &ClearDialog)
}

fn send(
    w: &mut PluginWorld<'_>,
    player: u128,
    packet: &impl hybrid_protocol::Packet,
) -> Result<()> {
    let entities = w.0.entities_mut();
    let id = entities
        .player_by_uuid(player)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let p = entities
        .player(id)
        .ok_or_else(|| Error::not_found("no such player"))?;
    p.connection.sink.send(packet);
    Ok(())
}
