//! How single viewers see real entities (`client.entity_view`). The host keeps the views and
//! applies them to the packets of each viewer; here the server turns a plugin's NBT into one
//! and sends the entity's data again whenever a view comes or goes, so the viewer sees the
//! change at once.

use std::collections::HashSet;

use hybrid_nbt::Compound;
use hybrid_plugin_host::EntityView;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::SetEntityData;
use hybrid_protocol::types::RawBytes;

use crate::PluginFrame;
use crate::player_list::Uuid;

/// `entity_view`: the plugin's view of the entity for the viewer; empty NBT removes it.
pub fn set(
    global: &dyn PluginFrame,
    plugin: &str,
    viewer: u128,
    entity: i32,
    nbt: &Compound,
) -> Result<()> {
    super::require(global, viewer)?;
    let view = if nbt.is_empty() {
        None
    } else {
        let view = hybrid_game::entity_view::entity_view(nbt).map_err(Error::invalid)?;
        Some(EntityView {
            set: view.set,
            clear: view.clear,
            items: view.items,
        })
    };
    global
        .plugin()
        .plugins
        .set_entity_view(plugin, viewer, entity, view)
        .map_err(|code| match code {
            hybrid_abi::status::LIMIT => {
                Error::new(code, "the viewer has too many entity views")
            }
            code => Error::new(code, "entity views need the server's packet protocol"),
        })?;
    resend(global, viewer, entity);
    Ok(())
}

/// A plugin was disabled: its views go and their viewers see the entities' own data again.
pub fn plugin_disabled(global: &dyn PluginFrame, plugin: &str) {
    for (viewer, entity) in global.plugin().plugins.drop_entity_views(plugin) {
        resend(global, viewer, entity);
    }
}

/// Sends all data of the entity to the viewer from the viewer's world, where the host lays the
/// views over it. Nothing when the viewer or the entity is not there: the views apply when it
/// spawns for the viewer.
fn resend(global: &dyn PluginFrame, viewer: u128, entity: i32) {
    let Some(world) = global.parts().roster.players.world_of(Uuid(viewer)) else {
        return;
    };
    global.run_in_world(world, move |w| {
        let entities = w.entities();
        let Some(items) = entities
            .by_network_id(entity)
            .and_then(|id| hybrid_game::player::all_entity_data(entities, id))
        else {
            return;
        };
        let packet = SharedPacket::of(&SetEntityData {
            entity_id: entity,
            items: RawBytes(items),
        });
        let frame = w.plugin_frame();
        super::send_to(&*frame, &HashSet::from([viewer]), &[packet]);
    });
}
