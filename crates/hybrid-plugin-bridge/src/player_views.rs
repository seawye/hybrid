//! `hybrid.players` 1.4 for plugins: what one player alone sees (fake blocks, signs and
//! equipment, resource packs, its player list entry, books and sign editors) and its item
//! cooldowns.

use hybrid_data::names;
use std::sync::Arc;

use hybrid_abi::players::{
    BlockChange, EquipmentItem, ResourcePackSpec, SignSpec, equipment_slot, sign_flag,
};
use hybrid_abi::{BlockPos as AbiPos, ItemStack as Handle, Items, Text as AbiText};
use hybrid_base::SectionPos;
use hybrid_game::block::{DYE_COLORS, Sign, SignText};
use hybrid_game::level::BlockEntity;
use hybrid_plugin_host::Text;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::packets::play::clientbound::{
    BlockEntityData, BlockUpdate, OpenBook, OpenSignEditor, PlayerInfoRemove, PlayerInfoUpdate,
    ResourcePackPop, ResourcePackPush, SectionBlocksUpdate, SetEquipment, SetPlayerInventory,
    info_action,
};
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::{BlockPos as WirePos, Uuid as WireUuid};

use super::{PluginWorld, ReadWorld, Services, component, field_items, field_str, field_text};
use crate::player_list::Uuid;

/// The most block changes of one `send_block_changes` call.
const MAX_BLOCK_CHANGES: usize = 4096;

fn wire(pos: AbiPos) -> WirePos {
    WirePos {
        x: pos.x,
        y: pos.y,
        z: pos.z,
    }
}

/// `send_block_changes`: one `block_update` per section with a single change, else one
/// `section_blocks_update` per section.
pub(super) fn send_block_changes(
    s: &Services,
    player: u128,
    changes: &[BlockChange],
) -> Result<()> {
    if changes.len() > MAX_BLOCK_CHANGES {
        return Err(Error::invalid("too many block changes in one call"));
    }
    let mut packed = changes
        .iter()
        .map(|c| {
            let state = super::blocks::plugin_state(c.state)
                .ok_or_else(|| Error::invalid("unknown block state id"))?;
            let (x, y, z) = (c.pos.x, c.pos.y, c.pos.z);
            let section = SectionPos::new(x >> 4, y >> 4, z >> 4).as_long();
            let local = ((x & 15) << 8) | ((z & 15) << 4) | (y & 15);
            Ok((section, (i64::from(state.0) << 12) | i64::from(local), c))
        })
        .collect::<Result<Vec<_>>>()?;
    packed.sort_by_key(|&(section, _, _)| section);
    let sink = s.sink_of(player)?;
    for group in packed.chunk_by(|a, b| a.0 == b.0) {
        match group {
            [(_, _, c)] => {
                sink.send(&BlockUpdate {
                    pos: wire(c.pos),
                    state: i32::from(
                        super::blocks::plugin_state(c.state).map_or(0, |state| state.0),
                    ),
                });
            }
            _ => {
                sink.send(&SectionBlocksUpdate {
                    section: group[0].0,
                    changes: group.iter().map(|&(_, change, _)| change).collect(),
                });
            }
        }
    }
    Ok(())
}

/// The up to four lines of a sign side a plugin passes.
fn lines(spec: &SignSpec, items: Items<AbiText>) -> Result<[Component; 4]> {
    let items = field_items(spec, items);
    if items.len() > 4 {
        return Err(Error::invalid("a sign side has four lines"));
    }
    let mut out = std::array::from_fn(|_| Component::empty());
    for (line, text) in out.iter_mut().zip(items) {
        *line = component(field_text(spec, *text)?);
    }
    Ok(out)
}

/// `send_sign`: the sign's client data (`getUpdateTag`) as a `block_entity_data` packet.
pub(super) fn send_sign(s: &Services, player: u128, pos: AbiPos, spec: &SignSpec) -> Result<()> {
    if (spec.size as usize) < size_of::<SignSpec>() {
        return Err(Error::invalid("the sign record is too small"));
    }
    let color = field_str(spec, spec.color)?;
    let color = if color.is_empty() {
        "black"
    } else {
        DYE_COLORS
            .iter()
            .copied()
            .find(|&c| c == color)
            .ok_or_else(|| Error::invalid("unknown dye colour"))?
    };
    let side = |messages| SignText {
        messages,
        filtered: None,
        color,
        glowing: spec.flags & sign_flag::GLOWING != 0,
    };
    let sign = Sign {
        front: side(lines(spec, spec.front)?),
        back: side(lines(spec, spec.back)?),
        ..Sign::default()
    };
    let mut nbt = hybrid_nbt::Compound::new();
    sign.save(&mut nbt);
    let mut bytes = Vec::new();
    hybrid_nbt::write::write_network_compound(&nbt, &mut bytes)
        .map_err(|_| Error::invalid("the sign's text is too large"))?;
    let kind = if spec.flags & sign_flag::HANGING != 0 {
        names::block_entity_type::HANGING_SIGN
    } else {
        names::block_entity_type::SIGN
    };
    let kind = hybrid_data::registry::BLOCK_ENTITY_TYPE
        .id(kind)
        .ok_or_else(|| Error::code(hybrid_abi::status::ERROR))?;
    s.sink_of(player)?.send(&BlockEntityData {
        pos: wire(pos),
        kind: i32::from(kind),
        nbt: bytes,
    });
    Ok(())
}

/// `send_equipment`: a `set_equipment` packet of the slots.
pub(super) fn send_equipment(
    s: &Services,
    player: u128,
    entity: i32,
    items: &[EquipmentItem],
) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let slots = items
        .iter()
        .map(|i| {
            let slot = u8::try_from(i.slot)
                .ok()
                .filter(|&s| u32::from(s) <= equipment_slot::SADDLE)
                .ok_or_else(|| Error::invalid("unknown equipment slot"))?;
            Ok((slot, s.stacks.get(i.stack)?))
        })
        .collect::<Result<Vec<_>>>()?;
    if slots.len() > 8 {
        return Err(Error::invalid("too many equipment slots"));
    }
    s.sink_of(player)?.send(&SetEquipment {
        entity_id: entity,
        slots,
    });
    Ok(())
}

/// `push_resource_pack`: `resource_pack_push`.
pub(super) fn push_resource_pack(
    s: &Services,
    player: u128,
    pack: &ResourcePackSpec,
) -> Result<()> {
    if (pack.size as usize) < size_of::<ResourcePackSpec>() {
        return Err(Error::invalid("the resource pack record is too small"));
    }
    let (url, hash) = (field_str(pack, pack.url)?, field_str(pack, pack.hash)?);
    if url.is_empty() || url.len() > 32767 {
        return Err(Error::invalid("the URL is empty or too long"));
    }
    if !hash.is_empty() && (hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err(Error::invalid("the hash is no SHA-1 in hexadecimal digits"));
    }
    let prompt = if pack.prompt.text.len == 0 {
        None
    } else {
        Some(component(field_text(pack, pack.prompt)?))
    };
    s.sink_of(player)?.send(&ResourcePackPush {
        id: WireUuid(pack.id.to_u128()),
        url: url.to_owned(),
        hash: hash.to_ascii_lowercase(),
        required: pack.required != 0,
        prompt,
    });
    Ok(())
}

/// `pop_resource_pack`: `resource_pack_pop` of one pack or all.
pub(super) fn pop_resource_pack(s: &Services, player: u128, id: u128, all: bool) -> Result<()> {
    s.sink_of(player)?.send(&ResourcePackPop {
        id: (!all).then_some(WireUuid(id)),
    });
    Ok(())
}

/// `set_display_name`: the name the player's chat messages show; an empty text clears it.
pub(super) fn set_chat_name(s: &Services, player: u128, name: Text<'_>) -> Result<()> {
    let global = s.live()?;
    let name = match name {
        Text::Plain("") | Text::Json("") => None,
        t => Some(component(t)),
    };
    if global
        .parts()
        .roster
        .players
        .set_chat_name(Uuid(player), name)
    {
        Ok(())
    } else {
        Err(Error::not_found("the player is not online"))
    }
}

/// `set_list_name` / `set_list_order`: changes the player's tab list entry and tells everyone
/// that sees it.
pub(super) fn set_list_entry(
    s: &Services,
    player: u128,
    name: Option<Text<'_>>,
    order: Option<i32>,
) -> Result<()> {
    let global = s.live()?;
    let uuid = Uuid(player);
    if !global.parts().roster.players.contains(uuid) {
        return Err(Error::not_found("the player is not online"));
    }
    let name = name.and_then(|t| match t {
        Text::Plain("") | Text::Json("") => None,
        t => Some(component(t)),
    });
    let mut actions = 0;
    global.parts().roster.players.update_info(uuid, |e| {
        if let Some(order) = order {
            e.list_order = order;
            actions = info_action::UPDATE_LIST_ORDER;
        } else {
            e.display_name = name;
            actions = info_action::UPDATE_DISPLAY_NAME;
        }
    });
    if let Some(entry) = global
        .parts()
        .roster
        .players
        .info_entries()
        .into_iter()
        .find(|e| e.uuid == player)
    {
        global.parts().roster.players.broadcast_info(
            &PlayerInfoUpdate {
                actions,
                ..hybrid_game::player::player_info_add([&entry])
            },
            None,
        );
    }
    Ok(())
}

/// `setEntityHidden` of a player also takes it off the viewer's tab list (Paper's
/// `hidePlayer`), or puts it back.
pub(super) fn set_player_listed(w: &PluginWorld<'_>, viewer: u128, other: u128, hidden: bool) {
    if viewer == other {
        return;
    }
    let Some((sink, entry)) =
        w.1.parts()
            .roster
            .players
            .set_hidden(Uuid(viewer), other, hidden)
    else {
        return;
    };
    match (hidden, entry) {
        (true, Some(_)) => {
            sink.send(&PlayerInfoRemove {
                ids: vec![WireUuid(other)],
            });
        }
        (false, Some(entry)) => {
            sink.send(&hybrid_game::player::player_info_add([&entry]));
        }
        _ => {}
    }
}

/// The ticks left of a player's item cooldown group.
pub(super) fn cooldown(w: &impl ReadWorld, player: u128, group: &str) -> Result<i32> {
    let entities = w.entities()?;
    let p = entities
        .player_by_uuid(player)
        .and_then(|id| entities.player(id))
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    Ok(p.survival
        .cooldowns
        .remaining(&hybrid_data::registry::qualify(group)))
}

/// Starts (or with 0 ticks ends) an item cooldown group of a player.
pub(super) fn set_cooldown(
    w: &mut PluginWorld<'_>,
    player: u128,
    group: &str,
    ticks: i32,
) -> Result<()> {
    if ticks < 0 {
        return Err(Error::invalid("a cooldown is never negative"));
    }
    let group = hybrid_data::registry::qualify(group);
    if hybrid_protocol::types::Identifier::new(&group).is_err() {
        return Err(Error::invalid("the group is no resource location"));
    }
    let entities = w.0.entities_mut();
    let p = entities
        .player_by_uuid(player)
        .and_then(|id| entities.player_mut(id))
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let sink = Arc::clone(&p.connection.sink);
    if ticks == 0 {
        p.survival.cooldowns.remove_group(&group, sink.as_ref());
    } else {
        p.survival.cooldowns.add_group(&group, ticks, sink.as_ref());
    }
    Ok(())
}

/// `Player.openBook`: the client is shown the book in the selected slot while it opens it,
/// then the slot's own stack again.
pub(super) fn open_book(w: &mut PluginWorld<'_>, player: u128, book: Handle) -> Result<()> {
    let mut stack = w.1.plugin().item_stacks.get(book)?;
    let kind = hybrid_game::item::item_id(&stack).name();
    if kind != names::item::WRITTEN_BOOK && kind != names::item::WRITABLE_BOOK {
        return Err(Error::invalid("the stack is no book"));
    }
    let world = w.0.id();
    let global = w.1;
    let (level, w_frame) = w.0.level_and_frame();
    let id = level
        .entities
        .player_by_uuid(player)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    hybrid_command_exec::resolve_book_stack(
        level,
        &global.parts(),
        w_frame,
        id,
        world,
        &mut stack,
    );
    let p = level
        .entities
        .player(id)
        .ok_or_else(|| Error::not_found("no such player"))?;
    let selected = p.inventory.selected;
    let own = p.inventory.get(selected).clone();
    let slot = i32::try_from(selected).map_err(|_| Error::code(hybrid_abi::status::ERROR))?;
    let sink = &p.connection.sink;
    sink.send(&SetPlayerInventory { slot, item: stack });
    sink.send(&OpenBook {
        hand: Hand::MainHand,
    });
    sink.send(&SetPlayerInventory { slot, item: own });
    Ok(())
}

/// `Player.openSign`: a sign of the world there lets the player edit it (`openTextEdit`);
/// anywhere else only the client's editor opens.
pub(super) fn open_sign(
    w: &mut PluginWorld<'_>,
    player: u128,
    pos: AbiPos,
    front: bool,
) -> Result<()> {
    let level = w.0.level_mut();
    let id = level
        .entities
        .player_by_uuid(player)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    let real = match level.block_entity_mut(at) {
        Some(BlockEntity::Sign(sign)) => {
            sign.editor = Some(player);
            true
        }
        _ => false,
    };
    let state = level.block(at);
    let sink = Arc::clone(
        &level
            .entities
            .player(id)
            .ok_or_else(|| Error::not_found("no such player"))?
            .connection
            .sink,
    );
    if real {
        sink.send(&BlockUpdate {
            pos: wire(pos),
            state: i32::from(state.0),
        });
    }
    sink.send(&OpenSignEditor {
        pos: wire(pos),
        front,
    });
    Ok(())
}
