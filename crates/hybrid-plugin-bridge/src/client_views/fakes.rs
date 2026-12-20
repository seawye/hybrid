//! Fake entities of plugins (holograms, packet NPCs): entities only their viewers see, with no
//! entity in a world behind them. Each lives in a private entity store (the stage), made from
//! its saved data by the same loader as a world's entities, so its spawn and data packets are
//! the ones a real entity of its kind sends. Its network id comes from the server's counter,
//! so it never meets a real entity's. A viewer sees it while it is in the fake's world within
//! its range; the tick spawns and removes it as viewers move, and after a respawn, a world
//! change or a reconfiguration (the client dropped its entities) it spawns again.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use hybrid_base::Vec3;
use hybrid_base::math::pack_degrees;
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_game::entities::Entities;
use hybrid_game::item::ItemStack;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    AddEntity, PositionMoveRotation, RemoveEntities, RotateHead, SetEntityData, SetEquipment,
    TeleportEntity,
};
use hybrid_protocol::types::{LpVec3, RawBytes, Uuid as WireUuid, VarIntList, Vec3 as WireVec3};
use hybrid_world::entity::{EntityId, NetworkIds, Rotation};
use hybrid_world::tracking::{EntityUpdate, Message};

use super::{Locked, check_limit, send_to, viewers};
use crate::PluginFrame;
use hybrid_server_state::WorldId;

/// Where a fake entity is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub world: WorldId,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// A new fake entity.
#[derive(Debug, Clone)]
pub struct FakeSpec {
    pub kind: EntityTypeId,
    /// `None`: a random UUID.
    pub uuid: Option<u128>,
    pub place: Place,
    /// Its saved data besides the type, UUID, position and rotation.
    pub nbt: Compound,
    /// In blocks; 0: the kind's tracking range.
    pub range: f64,
}

#[derive(Debug)]
struct Fake {
    owner: String,
    /// Its entity in the stage; none for a fake player (no data of its own).
    entity: Option<EntityId>,
    kind: EntityTypeId,
    uuid: u128,
    network_id: i32,
    place: Place,
    range_sq: f64,
    /// Its saved data as it was made.
    nbt: Compound,
    equipment: Vec<(u8, ItemStack)>,
    /// The viewers and whether their client has it now.
    viewers: HashMap<u128, bool>,
}

/// The fake entities of the server.
#[derive(Debug, Default)]
pub(super) struct Fakes {
    stage: Entities,
    by_id: HashMap<i32, Fake>,
}

impl Fakes {
    pub(super) fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// A viewer's client dropped its entities: they spawn again with the next tick.
    pub(super) fn forget_spawned(&mut self, viewer: u128) {
        for fake in self.by_id.values_mut() {
            if let Some(spawned) = fake.viewers.get_mut(&viewer) {
                *spawned = false;
            }
        }
    }

    /// A viewer left.
    pub(super) fn forget_viewer(&mut self, viewer: u128) {
        for fake in self.by_id.values_mut() {
            fake.viewers.remove(&viewer);
        }
    }
}

/// A fake of the plugin `owner`: `NOT_FOUND` for an unknown id or one of another plugin.
fn owned<'a>(by_id: &'a mut HashMap<i32, Fake>, owner: &str, id: i32) -> Result<&'a mut Fake> {
    by_id
        .get_mut(&id)
        .filter(|f| f.owner == owner)
        .ok_or_else(|| Error::not_found("no fake entity of the plugin with this id"))
}

/// The saved data a fake is made of: the plugin's with its type, UUID, place and no passengers.
fn saved_data(kind: EntityTypeId, uuid: u128, place: &Place, mut nbt: Compound) -> Compound {
    nbt.remove("Passengers");
    nbt.insert("id", Tag::String(kind.name().to_owned()));
    nbt.insert("UUID", Tag::uuid(uuid));
    nbt.insert(
        "Pos",
        Tag::List(List(vec![
            Tag::Double(place.pos.x),
            Tag::Double(place.pos.y),
            Tag::Double(place.pos.z),
        ])),
    );
    nbt.insert(
        "Rotation",
        Tag::List(List(vec![Tag::Float(place.yaw), Tag::Float(place.pitch)])),
    );
    nbt
}

/// Makes the fake's entity in the stage under `network_id`; none for a fake player.
fn make(
    seeds: &hybrid_game::seeds::Seeds,
    game_data: Option<&hybrid_gamedata::GameData>,
    stage: &mut Entities,
    kind: EntityTypeId,
    network_id: i32,
    nbt: Compound,
) -> Result<Option<EntityId>> {
    if kind == ids::PLAYER {
        return Ok(None);
    }
    hybrid_game::level::load_detached(
        seeds,
        game_data,
        stage,
        &NetworkIds::starting_at(network_id),
        nbt,
    )
    .map(Some)
    .ok_or_else(|| {
        Error::new(
            hybrid_abi::status::UNSUPPORTED,
            "the server does not model this entity type, or the data makes no entity",
        )
    })
}

/// Takes the fake's entity out of the stage.
fn unmake(stage: &mut Entities, entity: Option<EntityId>) {
    if let Some(entity) = entity
        && stage.store.get(entity).is_some()
    {
        stage.despawn_unspawned(entity);
        stage.take_destroyed();
    }
}

/// `fake_spawn`.
pub(super) fn spawn(
    seeds: &hybrid_game::seeds::Seeds,
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    spec: FakeSpec,
) -> Result<i32> {
    let game = global.parts().world.game();
    let data = Some(&*game);
    let fakes = &mut state.fakes;
    check_limit(fakes.by_id.values().map(|f| f.owner.as_str()), owner)?;
    let uuid = spec.uuid.unwrap_or_else(super::new_uuid);
    let nbt = saved_data(spec.kind, uuid, &spec.place, spec.nbt);
    let network_id = global.parts().roster.network_ids.next().0;
    let entity = make(
        seeds,
        data,
        &mut fakes.stage,
        spec.kind,
        network_id,
        nbt.clone(),
    )?;
    let range = if spec.range > 0.0 {
        spec.range
    } else {
        f64::from(spec.kind.info().tracking_range.max(1)) * 16.0
    };
    fakes.by_id.insert(
        network_id,
        Fake {
            owner: owner.to_owned(),
            entity,
            kind: spec.kind,
            uuid,
            network_id,
            place: spec.place,
            range_sq: range * range,
            nbt,
            equipment: Vec::new(),
            viewers: HashMap::new(),
        },
    );
    Ok(network_id)
}

/// The packets that spawn a fake on a client: its spawn with its data and equipment.
fn spawn_packets(stage: &Entities, fake: &Fake) -> Vec<Arc<SharedPacket>> {
    let p = &fake.place;
    let Some(entity) = fake.entity else {
        // A fake player: the client makes it from the tab list entry of its UUID.
        let mut packets = vec![SharedPacket::of(&AddEntity {
            entity_id: fake.network_id,
            uuid: WireUuid(fake.uuid),
            entity_type: i32::from(ids::PLAYER.0),
            position: WireVec3 {
                x: p.pos.x,
                y: p.pos.y,
                z: p.pos.z,
            },
            movement: LpVec3(WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            x_rot: pack_degrees(p.pitch),
            y_rot: pack_degrees(p.yaw),
            y_head_rot: pack_degrees(p.yaw),
            data: 0,
        })];
        equipment_packet(fake, &mut packets);
        return packets;
    };
    let spawn = Message::unaddressed(
        entity,
        hybrid_world::entity::NetworkId(fake.network_id),
        EntityUpdate::Spawn {
            kind: fake.kind,
            uuid: fake.uuid,
            pos: p.pos,
            velocity: Vec3::ZERO,
            y_rot: pack_degrees(p.yaw),
            x_rot: pack_degrees(p.pitch),
            y_head_rot: pack_degrees(p.yaw),
        },
    );
    let mut packets = hybrid_game::player::encode_update(&spawn, stage).unwrap_or_default();
    equipment_packet(fake, &mut packets);
    packets
}

/// The fake's equipment, if it shows any.
fn equipment_packet(fake: &Fake, packets: &mut Vec<Arc<SharedPacket>>) {
    if !fake.equipment.is_empty() {
        packets.push(SharedPacket::of(&SetEquipment {
            entity_id: fake.network_id,
            slots: fake.equipment.clone(),
        }));
    }
}

fn remove_packet(fake: &Fake) -> Arc<SharedPacket> {
    SharedPacket::of(&RemoveEntities {
        ids: VarIntList(vec![fake.network_id]),
    })
}

/// The viewers whose client has the fake now.
fn spawned(fake: &Fake) -> HashSet<u128> {
    fake.viewers
        .iter()
        .filter(|(_, s)| **s)
        .map(|(&v, _)| v)
        .collect()
}

/// Where the online players are.
type Positions = HashMap<u128, (WorldId, Vec3)>;

fn positions(global: &dyn PluginFrame) -> Positions {
    global
        .parts()
        .roster
        .players
        .presences()
        .into_iter()
        .filter_map(|(uuid, world, presence)| Some((uuid.0, (world, presence.latest()?.pos))))
        .collect()
}

/// Spawns the fake for viewers that see it now and removes it for those that no longer do.
fn sync(stage: &Entities, fake: &mut Fake, global: &dyn PluginFrame, positions: &Positions) {
    let (mut show, mut hide) = (HashSet::new(), HashSet::new());
    for (&viewer, spawned) in &mut fake.viewers {
        let sees = positions.get(&viewer).is_some_and(|&(world, pos)| {
            world == fake.place.world && pos.distance_to_sqr(fake.place.pos) <= fake.range_sq
        });
        if sees != *spawned {
            *spawned = sees;
            if sees { &mut show } else { &mut hide }.insert(viewer);
        }
    }
    if !show.is_empty() {
        send_to(global, &show, &spawn_packets(stage, fake));
    }
    if !hide.is_empty() {
        send_to(global, &hide, &[remove_packet(fake)]);
    }
}

/// The tick: every fake for its viewers as they are now.
pub(super) fn tick(state: &mut Locked<'_>, global: &dyn PluginFrame) {
    let positions = positions(global);
    let fakes = &mut state.fakes;
    for fake in fakes.by_id.values_mut() {
        if !fake.viewers.is_empty() {
            sync(&fakes.stage, fake, global, &positions);
        }
    }
}

/// `fake_show`: new viewers in range see it at once.
pub(super) fn show(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    id: i32,
    named: &[u128],
    shown: bool,
) -> Result<()> {
    owned(&mut state.fakes.by_id, owner, id)?;
    let named = if shown {
        viewers(global, named)?
    } else {
        named.to_vec()
    };
    let fakes = &mut state.fakes;
    let fake = owned(&mut fakes.by_id, owner, id)?;
    if shown {
        for viewer in named {
            fake.viewers.entry(viewer).or_insert(false);
        }
        sync(&fakes.stage, fake, global, &positions(global));
    } else {
        let gone: HashSet<u128> = named
            .iter()
            .filter(|v| fake.viewers.remove(v) == Some(true))
            .copied()
            .collect();
        send_to(global, &gone, &[remove_packet(fake)]);
    }
    Ok(())
}

/// `fake_move`: a teleport for its viewers; into another world it goes from them and spawns
/// for those there with the next tick.
pub(super) fn move_to(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    id: i32,
    to: Place,
) -> Result<()> {
    let fakes = &mut state.fakes;
    let fake = owned(&mut fakes.by_id, owner, id)?;
    let from = std::mem::replace(&mut fake.place, to);
    if let Some(mut e) = fake.entity.and_then(|e| fakes.stage.store.get_mut(e)) {
        e.set_pos(to.pos);
        e.set_rot(Rotation {
            y_rot: to.yaw,
            x_rot: to.pitch,
            y_head_rot: to.yaw,
        });
    }
    let seen = spawned(fake);
    if from.world != to.world {
        for spawned in fake.viewers.values_mut() {
            *spawned = false;
        }
        send_to(global, &seen, &[remove_packet(fake)]);
        return Ok(());
    }
    let teleport = SharedPacket::of(&TeleportEntity {
        entity_id: fake.network_id,
        change: PositionMoveRotation {
            position: WireVec3 {
                x: to.pos.x,
                y: to.pos.y,
                z: to.pos.z,
            },
            delta: WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            y_rot: to.yaw,
            x_rot: to.pitch,
        },
        relatives: 0,
        on_ground: false,
    });
    let head = SharedPacket::of(&RotateHead {
        entity_id: fake.network_id,
        head_y_rot: pack_degrees(to.yaw),
    });
    send_to(global, &seen, &[teleport, head]);
    Ok(())
}

/// `CompoundTag.merge`: compounds merge, other values replace.
fn merge(into: &mut Compound, from: &Compound) {
    for (key, value) in from.iter() {
        match (into.get_mut(key), value) {
            (Some(Tag::Compound(a)), Tag::Compound(b)) => merge(a, b),
            (_, value) => into.insert(key, value.clone()),
        }
    }
}

/// `fake_data`: the fake is made again of its merged data under its id; its viewers get all
/// its data.
pub(super) fn merge_data(
    seeds: &hybrid_game::seeds::Seeds,
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    id: i32,
    nbt: &Compound,
) -> Result<()> {
    let game = global.parts().world.game();
    let game_data = Some(&*game);
    let fakes = &mut state.fakes;
    let fake = owned(&mut fakes.by_id, owner, id)?;
    if fake.kind == ids::PLAYER {
        return Err(Error::new(
            hybrid_abi::status::UNSUPPORTED,
            "a fake player has no data of its own",
        ));
    }
    let mut merged = fake.nbt.clone();
    merge(&mut merged, nbt);
    let merged = saved_data(fake.kind, fake.uuid, &fake.place, merged);
    unmake(&mut fakes.stage, fake.entity);
    let entity = match make(
        seeds,
        game_data,
        &mut fakes.stage,
        fake.kind,
        fake.network_id,
        merged.clone(),
    ) {
        Ok(entity) => entity,
        Err(e) => {
            // The old data made an entity before: it does again.
            fake.entity = make(
                seeds,
                game_data,
                &mut fakes.stage,
                fake.kind,
                fake.network_id,
                fake.nbt.clone(),
            )?;
            return Err(Error::invalid(format!(
                "the merged data makes no entity: {}",
                e.message()
            )));
        }
    };
    fake.entity = entity;
    fake.nbt = merged;
    if let Some(items) =
        entity.and_then(|e| hybrid_game::player::all_entity_data(&fakes.stage, e))
    {
        let packet = SharedPacket::of(&SetEntityData {
            entity_id: fake.network_id,
            items: RawBytes(items),
        });
        send_to(global, &spawned(fake), &[packet]);
    }
    Ok(())
}

/// `fake_equipment`: the slots named change, the others stay.
pub(super) fn equipment(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    id: i32,
    items: Vec<(u8, ItemStack)>,
) -> Result<()> {
    let fake = owned(&mut state.fakes.by_id, owner, id)?;
    for (slot, stack) in &items {
        fake.equipment.retain(|(s, _)| s != slot);
        fake.equipment.push((*slot, stack.clone()));
    }
    fake.equipment.sort_by_key(|(s, _)| *s);
    let packet = SharedPacket::of(&SetEquipment {
        entity_id: fake.network_id,
        slots: items,
    });
    send_to(global, &spawned(fake), &[packet]);
    Ok(())
}

/// `fake_remove`.
pub(super) fn remove(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    id: i32,
) -> Result<()> {
    let fakes = &mut state.fakes;
    owned(&mut fakes.by_id, owner, id)?;
    if let Some(fake) = fakes.by_id.remove(&id) {
        send_to(global, &spawned(&fake), &[remove_packet(&fake)]);
        unmake(&mut fakes.stage, fake.entity);
    }
    Ok(())
}

/// A disabled plugin's fakes go from their viewers.
pub(super) fn plugin_disabled(state: &mut Locked<'_>, global: &dyn PluginFrame, plugin: &str) {
    let ids: Vec<i32> = state
        .fakes
        .by_id
        .values()
        .filter(|f| f.owner == plugin)
        .map(|f| f.network_id)
        .collect();
    for id in ids {
        remove(state, global, plugin, id).ok();
    }
}
