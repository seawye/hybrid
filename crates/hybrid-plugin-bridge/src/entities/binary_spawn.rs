//! Typed entity spawn input for the summon loader.

use super::{Compound, Error, Result, Tag, keys, names, valid_pos, vec3, with_rotation};
use hybrid_abi::entities::{BinarySpawnSpec, spawn_flag};

#[cfg(test)]
use super::{Uuid, carries_data, to_vec3};

/// Build the same typed tags the summon loader consumes, without a text round trip.
pub(super) fn binary_spawn_data(
    spec: &BinarySpawnSpec,
) -> Result<(&'static str, [f64; 3], Compound)> {
    use names::entity_type::{BLOCK_DISPLAY, ITEM_DISPLAY, TEXT_DISPLAY};
    use spawn_flag::{HIDDEN_BY_DEFAULT, NO_GRAVITY, NOT_PERSISTENT};

    if (spec.size as usize) < size_of::<BinarySpawnSpec>()
        || spec.flags & !(HIDDEN_BY_DEFAULT | NO_GRAVITY | NOT_PERSISTENT) != 0
    {
        return Err(Error::invalid("invalid binary spawn size or flags"));
    }
    let kind = keys::require(spec.kind)?;
    let pos = vec3(spec.pos);
    if !valid_pos(pos) {
        return Err(Error::invalid("the position is out of range"));
    }
    let mut nbt = with_rotation(Compound::new(), spec.yaw, spec.pitch)?;
    if !spec.uuid.is_nil() {
        nbt.insert("UUID", Tag::uuid(spec.uuid.to_u128()));
    }
    if spec.flags & HIDDEN_BY_DEFAULT != 0 {
        nbt.insert("Hybrid.HiddenByDefault", true);
    }
    if spec.flags & NO_GRAVITY != 0 {
        nbt.insert("NoGravity", true);
    }
    if spec.flags & NOT_PERSISTENT != 0 {
        nbt.insert("Bukkit.persist", false);
    }
    if spec.teleport_duration != 0 {
        if !(1..=59).contains(&spec.teleport_duration)
            || !matches!(kind, BLOCK_DISPLAY | ITEM_DISPLAY | TEXT_DISPLAY)
        {
            return Err(Error::invalid("invalid display teleport duration"));
        }
        nbt.insert("teleport_duration", spec.teleport_duration);
    }
    if spec.block_state != 0 {
        let state = crate::blocks::plugin_state(spec.block_state)
            .filter(|_| kind == BLOCK_DISPLAY)
            .ok_or_else(|| Error::invalid("invalid block display state"))?;
        nbt.insert(
            "block_state",
            hybrid_game::level::block_entity::write_state_codec(state),
        );
    }
    Ok((kind, pos, nbt))
}

#[test]
fn binary_spawn_validates_before_summoning() {
    let mut spec = BinarySpawnSpec {
        size: hybrid_abi::size_of::<BinarySpawnSpec>(),
        kind: keys::intern(names::entity_type::BLOCK_DISPLAY).unwrap(),
        pos: to_vec3([1.0, 80.0, 2.0]),
        yaw: 90.0,
        pitch: 0.0,
        uuid: Uuid::from_u128(123),
        flags: 0,
        teleport_duration: 0,
        block_state: 0,
    };
    let (_, _, data) = binary_spawn_data(&spec).unwrap();
    assert_eq!(data.get_uuid("UUID"), Some(123));
    assert!(!carries_data(&data));
    spec.flags = 8;
    assert!(binary_spawn_data(&spec).is_err());
    spec.flags = 0;
    spec.block_state = u32::MAX;
    assert!(binary_spawn_data(&spec).is_err());
    spec.block_state = 0;
    spec.teleport_duration = 60;
    assert!(binary_spawn_data(&spec).is_err());
    spec.teleport_duration = 1;
    spec.kind = keys::intern(names::entity_type::ARMOR_STAND).unwrap();
    assert!(binary_spawn_data(&spec).is_err());
    spec.teleport_duration = 0;
    spec.size -= 1;
    assert!(binary_spawn_data(&spec).is_err());
}
