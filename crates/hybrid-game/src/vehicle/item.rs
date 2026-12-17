//! Boat items: placing a boat (`BoatItem.use`) and the entity data a vehicle item carries.

use crate::actions::{Game, PlayerUse};

#[allow(clippy::wildcard_imports, reason = "split out of the boat module")]
use super::*;

/// `BoatItem.use`: places a boat where the player looks at a block (outline shapes) or fluid
/// within its block interaction range, facing like the player, unless a pickable entity holds
/// the player's eyes or the boat would collide with blocks, entities or the world border.
/// Returns whether the item was used (the stack shrinks unless `infinite`).
pub fn use_boat_item(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    player: EntityId,
    stack: &mut ItemStack,
    infinite: bool,
) -> bool {
    let item_name = crate::item::item_id(stack).name();
    let Some(kind) = hybrid_data::registry::ENTITY_TYPE
        .id(item_name)
        .map(EntityTypeId)
        .and_then(BoatKind::of)
    else {
        return false;
    };
    // `blockInteractionRange()` with the creative mode modifier.
    let reach = ents.player(player).map_or(4.5, |p| {
        Game::interaction_ranges(env.data, &p.inventory, p.game_mode).0
    });
    // `getEyePosition()`: the eye height of the player's pose and scale (0.4 while swimming).
    let eye_height = crate::player_size::player_eye_height(ents, player);
    let Some(e) = ents.store.get(player) else {
        return false;
    };
    let rot = e.rot();
    let eye = e.pos() + Vec3::new(0.0, eye_height, 0.0);
    let look = crate::mob::missile::direction_from_rotation(rot.x_rot, rot.y_rot, 0.0);
    let Some(hit) = boat_hit(level, eye, look, reach) else {
        return false;
    };
    // A pickable entity around the player's eyes blocks it.
    let view = e
        .aabb()
        .expand_towards(look.x * 5.0, look.y * 5.0, look.z * 5.0)
        .inflate(1.0, 1.0, 1.0);
    let mut blocked = false;
    ents.store.for_each_in(&view, false, |o| {
        if o != player
            && can_be_picked(ents, o)
            && ents
                .store
                .get(o)
                .is_some_and(|oe| oe.aabb().contains(eye.x, eye.y, eye.z))
        {
            blocked = true;
        }
    });
    if blocked {
        return false;
    }
    let info = kind.kind.info();
    let half = f64::from(info.width) / 2.0;
    let boat_box = Aabb::new(
        hit.x - half,
        hit.y,
        hit.z - half,
        hit.x + half,
        hit.y + f64::from(info.height),
        hit.z + half,
    );
    let mut scratch = Vec::new();
    if !physics::no_collision(&level.view(), &boat_box, &mut scratch) {
        return false;
    }
    // `Level.noCollision(boat, box)`: entities it collides with and the world border too.
    let mut collides = false;
    ents.store
        .for_each_in(&boat_box.inflate(1.0e-7, 1.0e-7, 1.0e-7), false, |o| {
            if blocks_boat(&level.chunks, ents, o) {
                collides = true;
            }
        });
    if collides
        || !level
            .border
            .is_within_bounds(boat_box.min_x, boat_box.min_z)
        || !level
            .border
            .is_within_bounds(boat_box.max_x, boat_box.max_z)
    {
        return false;
    }
    let mut data = BoatData::new(kind, crate::seeds::new_entity_seed(env.seeds));
    data.custom_name = stack
        .component(hybrid_protocol::components::ids::CUSTOM_NAME)
        .map(Into::into);
    let uuid = crate::seeds::new_uuid(env.seeds);
    let id = spawn_boat(ents, network_ids, uuid, hit, rot.y_rot, data);
    apply_stack_entity_data(ents, id, stack, false);
    if !crate::minecart::hooks::created(level, ents, id, player) {
        return false;
    }
    // `gameEvent(player, ENTITY_PLACE, hitLocation)`.
    crate::output::game_event(
        env.out,
        crate::game_events::events().entity_place,
        hit,
        Some(player),
    );
    if !infinite {
        stack.shrink(1);
    }
    true
}

/// `getPlayerPOVHitResult(level, player, Fluid.ANY)` of `BoatItem.use`: where the look from
/// `eye` along `look` within `reach` first meets a block outline or any fluid. Eyes inside a
/// fluid hit it at once, so a boat used underwater goes to the eyes.
fn boat_hit(blocks: &dyn physics::Blocks, eye: Vec3, look: Vec3, reach: f64) -> Option<Vec3> {
    physics::clip_outline_fluids(blocks, eye, eye + look * reach).map(|(_, hit)| hit)
}

/// `EntityType.createDefaultStackConfig` on a new boat or minecart (after its custom name):
/// the stack's `custom_data` (`applyComponentsFromItemStack`) and its `entity_data`
/// (`updateCustomEntityTag`: same type only; command block and spawner minecarts only for an
/// operator, `op`), loaded like `TypedEntityData.loadInto` (the saved data merged with it, the
/// UUID kept).
pub fn apply_stack_entity_data(ents: &mut Entities, id: EntityId, stack: &ItemStack, op: bool) {
    use hybrid_nbt::{Compound, Tag};
    use hybrid_protocol::components::ids;
    if let Some(data) = stack.component(ids::CUSTOM_DATA).and_then(|w| {
        hybrid_item::item_nbt::component_to_nbt(ids::CUSTOM_DATA, w).and_then(|t| match t {
            Tag::Compound(c) => Some(c),
            _ => None,
        })
    }) {
        let mut extra = ents.extra(id).cloned().unwrap_or_default();
        extra.data = (!data.is_empty()).then_some(data);
        ents.set_extra(id, extra);
    }
    let Some(Tag::Compound(mut data)) = stack.component(ids::ENTITY_DATA).and_then(|w| {
        hybrid_protocol::components_nbt::to_nbt(
            ids::ENTITY_DATA,
            w,
            &hybrid_protocol::item::InstalledRegistries,
        )
        .ok()
    }) else {
        return;
    };
    let Some(kind) = ents.store.get(id).map(|e| e.kind()) else {
        return;
    };
    let same = match data.remove("id") {
        Some(Tag::String(t)) => hybrid_data::registry::is_identifier(kind.name(), &t),
        _ => false,
    };
    let op_only = crate::mob::animal::only_op_can_set_nbt(kind);
    if !same || (op_only && !op) {
        return;
    }
    let tag: Option<Compound> = {
        let Some(e) = ents.store.get(id) else {
            return;
        };
        if let Some(b) = ents.boat(id) {
            Some(crate::mob::nbt::save_boat(&e, b, None))
        } else {
            ents.minecart(id)
                .map(|m| crate::mob::nbt::save_minecart(&e, m))
        }
    };
    let Some(mut tag) = tag else {
        return;
    };
    crate::mob::entity_nbt::save_base(ents, id, &mut tag);
    tag.merge(&data);
    if let Some(b) = ents.boat_mut(id) {
        crate::mob::nbt::apply_boat(b, &tag);
    } else if let Some(m) = ents.minecart_mut(id) {
        crate::mob::nbt::apply_minecart(m, &tag);
    }
    crate::mob::entity_nbt::load_base(ents, id, &tag, true);
    let rotation = crate::mob::entity_nbt::rotation(tag.get("Rotation"));
    if let Some(mut e) = ents.store.get_mut(id) {
        if let Some(pos) = crate::mob::entity_nbt::vec3(tag.get("Pos")) {
            e.set_pos(pos);
        }
        if let Some(motion) = crate::mob::entity_nbt::motion(tag.get("Motion")) {
            e.set_velocity(motion);
        }
        if let Some((y, x)) = rotation {
            let mut rot = e.as_ref().rot();
            rot.y_rot = y;
            rot.x_rot = x;
            e.set_rot(rot);
        }
        e.mark_data_dirty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_data::block::BlockState;
    use hybrid_world::entity::Pose;

    /// Water up to y 69 (its top block without water above), stone below y 50.
    struct Pool;
    impl physics::Blocks for Pool {
        fn state(&self, pos: BlockPos) -> BlockState {
            if pos.y < 50 {
                hybrid_data::block::ids::STONE.default_state()
            } else if pos.y <= 69 {
                hybrid_data::block::ids::WATER.default_state()
            } else {
                BlockState::AIR
            }
        }
    }

    fn look(x_rot: f32) -> Vec3 {
        crate::mob::missile::direction_from_rotation(x_rot, 0.0, 0.0)
    }

    #[test]
    fn swimming_player_places_the_boat_at_its_eyes() {
        // A player swimming at feet y 60 has its eyes 0.4 up: the boat goes there, whichever
        // way it looks, not 1.62 up where standing eyes would be.
        let feet = Vec3::new(0.5, 60.0, 0.5);
        let eye = feet
            + Vec3::new(
                0.0,
                crate::player_size::eye_height(Pose::Swimming, 1.0),
                0.0,
            );
        for x_rot in [-90.0, 0.0, 45.0, 90.0] {
            let hit = boat_hit(&Pool, eye, look(x_rot), 4.5).expect("water hit");
            assert!((hit.y - eye.y).abs() < 0.005, "{x_rot}: {hit:?}");
        }
    }

    #[test]
    fn eyes_above_the_water_hit_its_surface() {
        // Standing eyes above the pool looking down: the source's shape ends 8/9 up its block.
        let eye = Vec3::new(0.5, 70.0 + f64::from(1.62f32), 0.5);
        let hit = boat_hit(&Pool, eye, look(90.0), 4.5).expect("surface hit");
        let surface = 69.0 + f64::from(8.0f32 / 9.0);
        assert!((hit.y - surface).abs() < 1.0e-4, "{hit:?}");
        assert!(boat_hit(&Pool, eye, look(-90.0), 4.5).is_none());
    }
}
