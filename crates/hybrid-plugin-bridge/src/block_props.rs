//! The block position properties of blocks 1.6 and 1.7: the height adjusted temperature, a
//! sign's editor, a container lid a plugin keeps open, whether a chest or ender chest is
//! blocked, and the Paper state of furnaces, campfires, brewing stands, sculk sensors and
//! creaking hearts.

use hybrid_abi::blocks::block_prop;
use hybrid_abi::{BlockPos, Uuid, Value, value_tag};
use hybrid_game::block;
use hybrid_game::level::{BlockEntity, Level};
use hybrid_nbt::Tag;
use hybrid_plugin_host::api::{Error, Result};

use super::entity_gaps::{boolean, flag, float, int, uuid, whole};
use super::{LevelWrite, ReadWorld};

fn at(pos: BlockPos) -> hybrid_base::BlockPos {
    hybrid_base::BlockPos::new(pos.x, pos.y, pos.z)
}

fn no_prop() -> Error {
    Error::invalid("the block has no such property")
}

/// A property of the block position.
pub(super) fn get(w: &impl ReadWorld, pos: BlockPos, prop: u32) -> Result<Value> {
    let level = w.level()?;
    let pos = at(pos);
    if level.loaded_block(pos).is_none() {
        return Err(Error::not_found("the chunk is not loaded"));
    }
    match prop {
        block_prop::TEMPERATURE => {
            let climate = level.climate().ok_or_else(no_prop)?;
            let biome = climate.biomes.get(level.biome(pos));
            let t = biome.temperature_at(pos.x, pos.y, pos.z, climate.sea_level);
            Ok(float(f64::from(t)))
        }
        block_prop::SIGN_EDITOR => match level.block_entity(pos) {
            Some(BlockEntity::Sign(s)) => Ok(Value {
                uuid: Uuid::from_u128(s.editor.unwrap_or(0)),
                tag: value_tag::UUID,
                ..float(0.0)
            }),
            _ => Err(no_prop()),
        },
        block_prop::LID_OPEN => hybrid_game::block::plugin_open(level, pos)
            .map(flag)
            .ok_or_else(no_prop),
        block_prop::CHEST_BLOCKED => {
            if level.block_entity(pos).is_none() {
                return Err(no_prop());
            }
            Ok(flag(hybrid_game::block::chest_blocked(level, pos)))
        }
        _ => paper_state(level, pos, prop),
    }
}

/// The Paper state of block entities (blocks 1.7).
fn paper_state(level: &Level, pos: hybrid_base::BlockPos, prop: u32) -> Result<Value> {
    let entity = level.block_entity(pos);
    match (prop, entity) {
        (block_prop::FURNACE_COOK_SPEED, Some(BlockEntity::Furnace(f))) => Ok(float(f.cook_speed)),
        (block_prop::CAMPFIRE_STOPPED, Some(BlockEntity::Campfire(c))) => {
            Ok(int(i64::from(c.stopped_mask())))
        }
        (block_prop::BREWING_RECIPE_TIME, Some(BlockEntity::BrewingStand(b))) => {
            Ok(int(i64::from(b.recipe_time)))
        }
        (block_prop::SCULK_LISTENER_RANGE, Some(BlockEntity::SculkSensor(s))) => {
            Ok(int(i64::from(s.listener_radius())))
        }
        (block_prop::CREAKING_HEART_CREAKING, _) => block::creaking_of(level, pos)
            .map(|c| uuid(c.unwrap_or(0)))
            .ok_or_else(no_prop),
        // `EnderChestBlock.useWithoutItem`: a block that conducts redstone above it.
        (block_prop::ENDER_CHEST_BLOCKED, Some(BlockEntity::EnderChest { .. })) => Ok(flag(
            Level::is_redstone_conductor(level.block(pos.offset(0, 1, 0))),
        )),
        _ => Err(no_prop()),
    }
}

/// Sets a property of the block position.
pub(super) fn set(w: &mut impl LevelWrite, pos: BlockPos, prop: u32, value: &Value) -> Result<()> {
    let level = w.level_mut()?;
    let pos = at(pos);
    if level.loaded_block(pos).is_none() {
        return Err(Error::not_found("the chunk is not loaded"));
    }
    match prop {
        block_prop::CLEAR_CUSTOM_NAME..=block_prop::CLEAR_FLOWER => {
            if value.tag != value_tag::BOOL || value.i != 1 {
                return Err(Error::invalid(
                    "expected true to clear a block entity field",
                ));
            }
            match (prop, level.block_entity_mut(pos).ok_or_else(no_prop)?) {
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::Beacon(c)) => c.custom_name = None,
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::CommandBlock(c)) => {
                    c.base.custom_name = None;
                }
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::Container(c)) => c.custom_name = None,
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::Hopper(c)) => c.custom_name = None,
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::Furnace(c)) => c.custom_name = None,
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::BrewingStand(c)) => {
                    c.custom_name = None;
                }
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::Crafter(c)) => c.custom_name = None,
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::Skull(c)) => c.custom_name = None,
                (block_prop::CLEAR_CUSTOM_NAME, BlockEntity::Banner(c)) => c.custom_name = None,
                (block_prop::CLEAR_PROFILE, BlockEntity::Skull(s)) => s.profile = None,
                (block_prop::CLEAR_NOTE_BLOCK_SOUND, BlockEntity::Skull(s)) => {
                    s.note_block_sound = None;
                }
                (block_prop::CLEAR_EXIT_PORTAL, BlockEntity::EndGateway(g)) => g.exit = None,
                (block_prop::CLEAR_FLOWER, BlockEntity::Beehive(h)) => h.flower_pos = None,
                _ => return Err(no_prop()),
            }
            level.block_entity_changed(pos);
            Ok(())
        }
        block_prop::SIGN_EDITOR => match level.block_entity_mut(pos) {
            Some(BlockEntity::Sign(s)) if value.tag == value_tag::UUID => {
                let u = value.uuid.to_u128();
                s.editor = (u != 0).then_some(u);
                Ok(())
            }
            _ => Err(no_prop()),
        },
        block_prop::LID_OPEN => {
            let open = boolean(value).map_err(|_| Error::invalid("not a boolean"))?;
            if hybrid_game::block::set_plugin_open(level, pos, open) {
                Ok(())
            } else {
                Err(no_prop())
            }
        }
        _ => set_paper_state(level, pos, prop, value),
    }
}

/// A whole number of at least `min` a property takes.
fn at_least(value: &Value, min: i32) -> Result<i32> {
    whole(value).ok().filter(|&n| n >= min).ok_or_else(|| {
        Error::invalid(format!(
            "the value must be a whole number of at least {min}"
        ))
    })
}

/// Sets the Paper state of a block entity (blocks 1.7); what Paper saves goes to the block
/// entity's foreign keys.
fn set_paper_state(
    level: &mut Level,
    pos: hybrid_base::BlockPos,
    prop: u32,
    value: &Value,
) -> Result<()> {
    let level_data = level.game_data_arc().cloned();
    let (key, tag) = match (prop, level.block_entity_mut(pos)) {
        (block_prop::FURNACE_COOK_SPEED, Some(BlockEntity::Furnace(f))) => {
            let m = match value.tag {
                value_tag::FLOAT => value.f,
                value_tag::INT => f64::from(at_least(value, 0)?),
                _ => return Err(Error::invalid("not a number")),
            };
            if !(0.0..=200.0).contains(&m) {
                return Err(Error::invalid("the multiplier must be between 0 and 200"));
            }
            f.set_cook_speed(level_data.as_deref(), m);
            (
                block::COOK_SPEED_KEY,
                ((m - 1.0).abs() > f64::EPSILON).then_some(Tag::Double(m)),
            )
        }
        (block_prop::CAMPFIRE_STOPPED, Some(BlockEntity::Campfire(c))) => {
            let mask = u8::try_from(at_least(value, 0)?)
                .ok()
                .filter(|m| *m <= 0xF)
                .ok_or_else(|| Error::invalid("the mask has bits of slots 0 to 3 only"))?;
            (block::STOPPED_KEY, c.set_stopped_mask(mask))
        }
        (block_prop::BREWING_RECIPE_TIME, Some(BlockEntity::BrewingStand(b))) => {
            b.recipe_time = at_least(value, 1)?;
            (
                block::RECIPE_TIME_KEY,
                (b.recipe_time != block::BREW_TIME).then_some(Tag::Int(b.recipe_time)),
            )
        }
        (block_prop::SCULK_LISTENER_RANGE, Some(BlockEntity::SculkSensor(_))) => {
            let range = at_least(value, 1)?;
            level.block_entities.set_listener_range(pos, Some(range));
            return Ok(());
        }
        (block_prop::CREAKING_HEART_CREAKING, _) => return set_creaking(level, pos, value),
        _ => return Err(no_prop()),
    };
    level.block_entities.set_foreign(pos, key, tag);
    level.block_entity_changed(pos);
    Ok(())
}

fn set_creaking(level: &mut Level, pos: hybrid_base::BlockPos, value: &Value) -> Result<()> {
    if value.tag != value_tag::UUID {
        return Err(Error::invalid("not a UUID"));
    }
    let id = if value.uuid.is_nil() {
        None
    } else {
        Some(
            level
                .entities
                .store
                .by_uuid(value.uuid.to_u128())
                .ok_or_else(|| Error::invalid("the creaking is not in this world"))?,
        )
    };
    if block::set_creaking(level, pos, id) {
        Ok(())
    } else {
        Err(Error::invalid("not a creaking heart and a creaking"))
    }
}
