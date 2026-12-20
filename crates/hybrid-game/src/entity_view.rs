//! What a plugin shows one viewer of a real entity (`client.entity_view`): the data every
//! entity has (`Entity`'s synched data), named by the keys of its saved data, as the shared
//! flag bits and data values of `set_entity_data`.

use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::codec::{Encode, write_varint};
use hybrid_protocol::text::Component;
use hybrid_world::entity::{EntityFlags, Pose};

use crate::entity_data::{item, serializer};
use crate::player::pose_id;

/// The shared flags and data values of a view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityView {
    /// Shared flag bits shown set.
    pub set: u8,
    /// Shared flag bits shown clear.
    pub clear: u8,
    /// Other data values (index, serializer, value), without the terminator.
    pub items: Vec<u8>,
}

/// The flag keys and their shared flags.
const FLAGS: [(&str, EntityFlags); 7] = [
    ("HasVisualFire", EntityFlags::ON_FIRE),
    ("Sneaking", EntityFlags::CROUCHING),
    ("Sprinting", EntityFlags::SPRINTING),
    ("Swimming", EntityFlags::SWIMMING),
    ("Invisible", EntityFlags::INVISIBLE),
    ("Glowing", EntityFlags::GLOWING),
    ("FallFlying", EntityFlags::FALL_FLYING),
];

/// Pose names in protocol order (`Pose`).
const POSES: [(&str, Pose); 18] = [
    ("standing", Pose::Standing),
    ("fall_flying", Pose::FallFlying),
    ("sleeping", Pose::Sleeping),
    ("swimming", Pose::Swimming),
    ("spin_attack", Pose::SpinAttack),
    ("crouching", Pose::Crouching),
    ("long_jumping", Pose::LongJumping),
    ("dying", Pose::Dying),
    ("croaking", Pose::Croaking),
    ("using_tongue", Pose::UsingTongue),
    ("sitting", Pose::Sitting),
    ("roaring", Pose::Roaring),
    ("sniffing", Pose::Sniffing),
    ("emerging", Pose::Emerging),
    ("digging", Pose::Digging),
    ("sliding", Pose::Sliding),
    ("shooting", Pose::Shooting),
    ("inhaling", Pose::Inhaling),
];

/// `Entity` data ids.
const CUSTOM_NAME: u8 = 2;
const CUSTOM_NAME_VISIBLE: u8 = 3;
const SILENT: u8 = 4;
const NO_GRAVITY: u8 = 5;
const POSE: u8 = 6;
const TICKS_FROZEN: u8 = 7;

/// A number tag as an integer (`getBoolean`/`getInt` read any number).
fn int(key: &str, tag: &Tag) -> Result<i64, String> {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Vanilla's numeric tags truncate floating values the same way"
    )]
    match *tag {
        Tag::Byte(v) => Ok(i64::from(v)),
        Tag::Short(v) => Ok(i64::from(v)),
        Tag::Int(v) => Ok(i64::from(v)),
        Tag::Long(v) => Ok(v),
        Tag::Float(v) => Ok(v as i64),
        Tag::Double(v) => Ok(v as i64),
        _ => Err(format!("{key} is no number")),
    }
}

/// The view of binary-NBT keys of an entity's saved data; an unknown key or a wrong value is
/// an error naming it.
pub fn entity_view(nbt: &Compound) -> Result<EntityView, String> {
    let mut view = EntityView::default();
    for (key, tag) in nbt.iter() {
        if let Some((_, flag)) = FLAGS.iter().find(|(k, _)| *k == key) {
            let bit = flag.shared_byte();
            if int(key, tag)? != 0 {
                view.set |= bit;
                view.clear &= !bit;
            } else {
                view.clear |= bit;
                view.set &= !bit;
            }
            continue;
        }
        let out = &mut view.items;
        match key {
            "CustomName" => {
                let name = match tag {
                    Tag::String(s) if s.is_empty() => None,
                    tag => Some(
                        Component::try_from_nbt(tag)
                            .map_err(|_| "CustomName is no text component".to_owned())?,
                    ),
                };
                item(out, CUSTOM_NAME, serializer::OPTIONAL_COMPONENT, |o| {
                    o.push(u8::from(name.is_some()));
                    if let Some(name) = &name {
                        name.encode(o);
                    }
                });
            }
            "CustomNameVisible" | "Silent" | "NoGravity" => {
                let id = match key {
                    "CustomNameVisible" => CUSTOM_NAME_VISIBLE,
                    "Silent" => SILENT,
                    _ => NO_GRAVITY,
                };
                let on = int(key, tag)? != 0;
                item(out, id, serializer::BOOLEAN, |o| o.push(u8::from(on)));
            }
            "TicksFrozen" => {
                let ticks = i32::try_from(int(key, tag)?.max(0)).unwrap_or(i32::MAX);
                item(out, TICKS_FROZEN, serializer::INT, |o| {
                    write_varint(o, ticks);
                });
            }
            "Pose" => {
                let Tag::String(name) = tag else {
                    return Err("Pose is no pose name".to_owned());
                };
                let name = name.strip_prefix("minecraft:").unwrap_or(name);
                let (_, pose) = POSES
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(name))
                    .ok_or_else(|| format!("unknown pose {name}"))?;
                item(out, POSE, serializer::POSE, |o| {
                    write_varint(o, pose_id(*pose));
                });
            }
            _ => return Err(format!("{key} cannot be shown per viewer")),
        }
    }
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_flags_and_values() {
        let mut nbt = Compound::new();
        nbt.insert("Glowing", Tag::Byte(1));
        nbt.insert("Invisible", Tag::Byte(0));
        nbt.insert("Silent", Tag::Byte(1));
        nbt.insert("Pose", Tag::String("sleeping".to_owned()));
        let view = entity_view(&nbt).unwrap_or_default();
        assert_eq!((view.set, view.clear), (0x40, 0x20));
        assert_eq!(
            view.items,
            vec![SILENT, 8, 1, POSE, 20, 2],
            "Silent, then the sleeping pose"
        );
        nbt.insert("Health", Tag::Float(1.0));
        assert!(entity_view(&nbt).is_err());
        let mut bad = Compound::new();
        bad.insert("Pose", Tag::String("flying".to_owned()));
        assert!(entity_view(&bad).is_err());
    }
}
