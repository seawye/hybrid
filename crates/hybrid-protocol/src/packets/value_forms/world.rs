//! Value forms of world, container and block-entity packets: clicks, signs, beacons, command,
//! structure, jigsaw and test blocks, maps, block entity data, section updates and trades.

use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};

use super::compound;
use crate::codec::{Error, Result};
use crate::packets::play::clientbound::{
    BlockEntityData, GameTestHighlightPos, MapDecoration, MapItemData, MapPatch, MerchantOffers,
    OpenSignEditor, SectionBlocksUpdate, TestInstanceBlockStatus, TradeCost, TradeOffer,
};
use crate::packets::play::serverbound::{
    ContainerClick, ContainerInput, EditBook, HashedItem, HashedStack, JigsawGenerate,
    RawComponent, SetBeacon, SetCommandBlock, SetCommandMinecart, SetCreativeModeSlot,
    SetJigsawBlock, SetStructureBlock, SetTestBlock, SignUpdate, TestInstanceBlockAction,
    TestInstanceData,
};
use crate::text::Component;
use crate::types::RawNbt;
use crate::value::{
    BLOCK_STATE, Names, PacketFields, PacketValue, components_from_nbt, components_to_nbt, get,
    put, put_registry, registry_id, registry_tag,
};

/// `Rotation` in id order.
const ROTATION: &str = "enum:none,clockwise_90,clockwise_180,counterclockwise_90";

crate::value_enum!(ContainerInput {
    Pickup,
    QuickMove,
    Swap,
    Clone,
    Throw,
    QuickCraft,
    PickupAll
});
crate::value_packet!(SignUpdate { pos, lines, front });
crate::value_packet!(SetBeacon {
    primary = names::registry::MOB_EFFECT,
    secondary = names::registry::MOB_EFFECT
});
crate::value_packet!(SetCreativeModeSlot { slot, item });
crate::value_packet!(EditBook { slot, pages, title });
crate::value_packet!(SetCommandBlock {
    pos,
    command,
    mode = "enum:sequence,auto,redstone",
    track_output,
    conditional,
    automatic
});
crate::value_packet!(SetCommandMinecart {
    entity,
    command,
    track_output
});
crate::value_packet!(SetStructureBlock {
    pos,
    update_type = "enum:update_data,save_area,load_area,scan_area",
    mode = "enum:save,load,corner,data",
    name,
    offset,
    size,
    mirror = "enum:none,left_right,front_back",
    rotation = ROTATION,
    data,
    ignore_entities,
    strict,
    show_air,
    show_bounding_box,
    integrity,
    seed
});
crate::value_packet!(SetJigsawBlock {
    pos,
    name,
    target,
    pool,
    final_state,
    joint,
    selection_priority,
    placement_priority
});
crate::value_packet!(JigsawGenerate {
    pos,
    levels,
    keep_jigsaws
});
crate::value_packet!(SetTestBlock {
    pos,
    mode = "enum:start,log,fail,accept",
    message
});
crate::value_struct!(TestInstanceData {
    test,
    size,
    rotation = ROTATION,
    ignore_entities,
    status = "enum:cleared,running,finished",
    error_message
});
crate::value_packet!(TestInstanceBlockAction {
    pos,
    action = "enum:init,query,set,reset,save,export,run",
    data
});
crate::value_packet!(TestInstanceBlockStatus { status, size });
crate::value_packet!(GameTestHighlightPos { absolute, relative });
crate::value_packet!(OpenSignEditor { pos, front });
crate::value_struct!(MapDecoration {
    kind = names::registry::MAP_DECORATION_TYPE,
    x,
    y,
    rot,
    name
});
crate::value_struct!(MapPatch {
    start_x,
    start_y,
    width,
    height,
    colors
});
crate::value_packet!(MapItemData {
    map_id,
    scale,
    locked,
    decorations,
    patch
});
crate::value_struct!(TradeOffer {
    cost_a,
    result,
    cost_b,
    out_of_stock,
    uses,
    max_uses,
    xp,
    special_price,
    price_multiplier,
    demand
});
crate::value_packet!(MerchantOffers {
    container_id,
    offers,
    villager_level,
    villager_xp,
    show_progress,
    can_restock
});

impl PacketValue for RawComponent {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        self.component()
            .map_or_else(|| Tag::String(String::new()), |c| c.to_tag(names))
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        Component::from_tag(tag, names).map(|c| RawComponent::new(&c))
    }
}

/// An item cost: `{id, count, components}` like an item stack, the components being exact
/// matches.
impl PacketValue for TradeCost {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        put_registry(&mut c, "id", names::registry::ITEM, self.item, names);
        c.insert("count", Tag::Int(self.count));
        let (components, wire) =
            components_to_nbt(self.components.iter().map(|(t, v)| (*t, &**v)), names);
        if !components.is_empty() {
            c.insert("components", components);
        }
        if !wire.is_empty() {
            c.insert("wire_components", wire);
        }
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        Ok(Self {
            item: crate::value::get_registry(
                c,
                "id",
                names::registry::ITEM,
                "missing field id",
                names,
            )?,
            count: get(c, "count", "missing field count", names)?,
            components: components_from_nbt(
                c.get("components").and_then(Tag::as_compound),
                c.get("wire_components").and_then(Tag::as_compound),
                names,
            )?,
        })
    }
}

/// The name of data component type `id`, or the id itself.
fn component_tag(id: i32) -> Tag {
    u16::try_from(id)
        .ok()
        .and_then(crate::components_nbt::type_name)
        .map_or(Tag::Int(id), Tag::from)
}

/// A data component type by name or id.
fn component_id(tag: &Tag) -> Result<i32> {
    match tag.as_str() {
        Some(name) => crate::components_nbt::type_by_name(name)
            .map(i32::from)
            .ok_or(Error::Invalid("unknown component type")),
        None => {
            i32::try_from(crate::value::int(tag)?).map_err(|_| Error::Invalid("component type"))
        }
    }
}

/// A stack as the client hashes it: `{}` for an empty one, else `{id, count, components:
/// {type: hash}, removed: [type]}`.
impl PacketValue for HashedStack {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let Some(item) = &self.item else {
            return Tag::Compound(Compound::new());
        };
        let mut c = Compound::new();
        put_registry(&mut c, "id", names::registry::ITEM, item.item, names);
        c.insert("count", Tag::Int(item.count));
        let mut components = Compound::new();
        for &(t, hash) in &item.added {
            match component_tag(t) {
                Tag::String(name) => components.insert(name, Tag::Int(hash)),
                _ => components.insert(t.to_string(), Tag::Int(hash)),
            }
        }
        c.insert("components", components);
        let removed = item.removed.iter().map(|&t| component_tag(t));
        c.insert("removed", List(removed.collect()));
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        if c.get("id").is_none() {
            return Ok(Self { item: None });
        }
        let mut added = Vec::new();
        for (name, hash) in c
            .get("components")
            .and_then(Tag::as_compound)
            .into_iter()
            .flat_map(Compound::iter)
        {
            let t = match name.parse::<i32>() {
                Ok(id) => id,
                Err(_) => component_id(&Tag::from(name))?,
            };
            added.push((t, i32::from_tag(hash, names)?));
        }
        let removed = match c.get("removed") {
            Some(Tag::List(l)) => l.0.iter().map(component_id).collect::<Result<_>>()?,
            Some(_) => return Err(Error::Invalid("removed components")),
            None => Vec::new(),
        };
        Ok(Self {
            item: Some(HashedItem {
                item: crate::value::get_registry(
                    c,
                    "id",
                    names::registry::ITEM,
                    "missing field id",
                    names,
                )?,
                count: get(c, "count", "missing field count", names)?,
                added,
                removed,
            }),
        })
    }
}

/// `container_click`: `changed` as `[{slot, item}]`.
impl PacketFields for ContainerClick {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let mut c = Compound::new();
        put(&mut c, "container_id", &self.container_id, names);
        put(&mut c, "state_id", &self.state_id, names);
        put(&mut c, "slot", &self.slot, names);
        put(&mut c, "button", &self.button, names);
        put(&mut c, "input", &self.input, names);
        let changed = self.changed.iter().map(|(slot, stack)| {
            Tag::Compound(
                Compound::new()
                    .with("slot", Tag::Short(*slot))
                    .with("item", stack.to_tag(names)),
            )
        });
        c.insert("changed", List(changed.collect()));
        put(&mut c, "carried", &self.carried, names);
        c
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        let changed = match c.get("changed") {
            Some(Tag::List(l)) => {
                l.0.iter()
                    .map(|t| {
                        let e = compound(t)?;
                        Ok((
                            get(e, "slot", "missing field slot", names)?,
                            get(e, "item", "missing field item", names)?,
                        ))
                    })
                    .collect::<Result<_>>()?
            }
            Some(_) => return Err(Error::Invalid("changed slots")),
            None => Vec::new(),
        };
        Ok(Self {
            container_id: get(c, "container_id", "missing field container_id", names)?,
            state_id: get(c, "state_id", "missing field state_id", names)?,
            slot: get(c, "slot", "missing field slot", names)?,
            button: get(c, "button", "missing field button", names)?,
            input: get(c, "input", "missing field input", names)?,
            changed,
            carried: get(c, "carried", "missing field carried", names)?,
        })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

/// `block_entity_data`: `{pos, kind, nbt}` with the data as NBT.
impl PacketFields for BlockEntityData {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let mut c = Compound::new();
        put(&mut c, "pos", &self.pos, names);
        put_registry(
            &mut c,
            "kind",
            names::registry::BLOCK_ENTITY_TYPE,
            self.kind,
            names,
        );
        c.insert("nbt", RawNbt(self.nbt.clone()).to_tag(names));
        c
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        Ok(Self {
            pos: get(c, "pos", "missing field pos", names)?,
            kind: crate::value::get_registry(
                c,
                "kind",
                names::registry::BLOCK_ENTITY_TYPE,
                "missing field kind",
                names,
            )?,
            nbt: get::<RawNbt>(c, "nbt", "missing field nbt", names)?.0,
        })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

/// `section_blocks_update`: `{section: [x, y, z], changes: [{pos: [x, y, z], state}]}`, the
/// positions relative to the section.
impl PacketFields for SectionBlocksUpdate {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let s = self.section;
        let section = [s >> 42, (s << 44) >> 44, (s << 22) >> 42]
            .map(|v| i32::try_from(v).unwrap_or_default());
        let changes = self.changes.iter().map(|&change| {
            let local = [(change >> 8) & 15, change & 15, (change >> 4) & 15]
                .map(|v| i32::try_from(v).unwrap_or_default());
            Tag::Compound(
                Compound::new()
                    .with("pos", Tag::IntArray(local.to_vec()))
                    .with("state", registry_tag(BLOCK_STATE, change >> 12, names)),
            )
        });
        Compound::new()
            .with("section", Tag::IntArray(section.to_vec()))
            .with("changes", List(changes.collect()))
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        let [x, y, z]: [i32; 3] = get(c, "section", "missing field section", names)?;
        let section = ((i64::from(x) & 0x3F_FFFF) << 42)
            | ((i64::from(z) & 0x3F_FFFF) << 20)
            | (i64::from(y) & 0xF_FFFF);
        let Some(Tag::List(list)) = c.get("changes") else {
            return Err(Error::Invalid("missing field changes"));
        };
        let mut changes = Vec::with_capacity(list.0.len());
        for t in &list.0 {
            let e = compound(t)?;
            let pos: [i32; 3] = get(e, "pos", "missing field pos", names)?;
            if pos.iter().any(|v| !(0..16).contains(v)) {
                return Err(Error::Invalid("position outside the section"));
            }
            let state = e
                .get("state")
                .ok_or(Error::Invalid("missing field state"))?;
            let state = u16::try_from(registry_id(BLOCK_STATE, state, names)?)
                .map(i64::from)
                .map_err(|_| Error::Invalid("block state id"))?;
            let [lx, ly, lz] = pos.map(i64::from);
            changes.push((state << 12) | (lx << 8) | (lz << 4) | ly);
        }
        Ok(Self { section, changes })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}
