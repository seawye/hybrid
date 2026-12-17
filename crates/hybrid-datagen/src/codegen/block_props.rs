//! Typed block state properties: one handle per Vanilla `Property` (name and value type), the
//! value enums, the value order tables of every distinct property and the slots of each block
//! (`hybrid_data::block::{Property, PropertySlot}`).
//!
//! A handle covers every distinct property with its name and value type (`age` 0..=7 and `age`
//! 0..=25 are both `AGE`; `facing` with four, five or six directions is `FACING`). A name with
//! more than one value type (`north` as a boolean, a wall side and a redstone side) needs an
//! entry in [`NAMED`]; the build fails until it has one.

use std::fmt::Write as _;

use crate::Result;

/// Enum-valued properties whose handle or value type is not the CamelCase of the property name:
/// `(property name, a value that tells the variant apart, handle, value type)`.
const NAMED: &[(&str, &str, &str, &str)] = &[
    ("half", "top", "HALF", "Half"),
    ("half", "upper", "DOUBLE_BLOCK_HALF", "DoubleBlockHalf"),
    ("type", "top", "SLAB_TYPE", "SlabType"),
    ("type", "single", "CHEST_TYPE", "ChestType"),
    ("type", "sticky", "PISTON_TYPE", "PistonType"),
    ("shape", "straight", "STAIRS_SHAPE", "StairsShape"),
    ("shape", "north_south", "RAIL_SHAPE", "RailShape"),
    ("mode", "compare", "COMPARATOR_MODE", "ComparatorMode"),
    ("mode", "save", "STRUCTURE_MODE", "StructureMode"),
    ("mode", "start", "TEST_BLOCK_MODE", "TestBlockMode"),
    ("north", "side", "NORTH_REDSTONE", "RedstoneSide"),
    ("east", "side", "EAST_REDSTONE", "RedstoneSide"),
    ("south", "side", "SOUTH_REDSTONE", "RedstoneSide"),
    ("west", "side", "WEST_REDSTONE", "RedstoneSide"),
    ("north", "low", "NORTH_WALL", "WallSide"),
    ("east", "low", "EAST_WALL", "WallSide"),
    ("south", "low", "SOUTH_WALL", "WallSide"),
    ("west", "low", "WEST_WALL", "WallSide"),
    ("part", "head", "PART", "BedPart"),
    ("hinge", "left", "HINGE", "DoorHingeSide"),
    ("face", "wall", "FACE", "AttachFace"),
    ("attachment", "single_wall", "ATTACHMENT", "BellAttachType"),
    ("leaves", "small", "LEAVES", "BambooLeaves"),
    ("thickness", "tip", "THICKNESS", "DripstoneThickness"),
    ("instrument", "harp", "INSTRUMENT", "NoteBlockInstrument"),
    ("orientation", "up_east", "ORIENTATION", "FrontAndTop"),
    ("side_chain", "center", "SIDE_CHAIN", "SideChainPart"),
];

const DIRECTIONS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
const AXES: [&str; 3] = ["x", "y", "z"];

/// The value type of a property.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Kind {
    Bool,
    Int,
    Direction,
    Axis,
    /// A generated enum.
    Enum(String),
}

impl Kind {
    fn rust(&self) -> &str {
        match self {
            Self::Bool => "bool",
            Self::Int => "i32",
            Self::Direction => "Direction",
            Self::Axis => "Axis",
            Self::Enum(name) => name,
        }
    }
}

/// The handles, value enums and per-property tables of the distinct properties.
pub(super) struct Handles {
    /// Handle of each distinct property (index into `names`).
    of_property: Vec<usize>,
    /// Handle names, property names and value types, by handle id.
    names: Vec<(String, String, Kind)>,
    /// Value enums with their values in ordinal order.
    enums: Vec<(String, Vec<String>)>,
    /// Per distinct property: value index → ordinal, and the smallest integer value.
    ordinals: Vec<Vec<u8>>,
    first: Vec<u8>,
}

fn kind_of(name: &str, values: &[String]) -> Result<(String, Kind)> {
    let upper = name.to_uppercase();
    if values == ["true", "false"] {
        return Ok((upper, Kind::Bool));
    }
    if values.iter().all(|v| v.parse::<u8>().is_ok()) {
        return Ok((upper, Kind::Int));
    }
    if values.iter().all(|v| DIRECTIONS.contains(&v.as_str())) {
        return Ok((upper, Kind::Direction));
    }
    if values.iter().all(|v| AXES.contains(&v.as_str())) {
        return Ok((upper, Kind::Axis));
    }
    let named: Vec<_> = NAMED
        .iter()
        .filter(|(n, v, ..)| *n == name && values.iter().any(|x| x == v))
        .collect();
    match named.as_slice() {
        [(_, _, handle, ty)] => Ok(((*handle).to_owned(), Kind::Enum((*ty).to_owned()))),
        [] => Ok((upper, Kind::Enum(super::camel(name)))),
        _ => Err(format!("block property {name}: more than one NAMED entry")),
    }
}

impl Handles {
    pub(super) fn new(props: &[(String, Vec<String>)]) -> Result<Self> {
        let mut names: Vec<(String, String, Kind)> = Vec::new();
        let mut enums: Vec<(String, Vec<String>)> = Vec::new();
        let mut of_property = Vec::new();
        for (name, values) in props {
            let (handle, kind) = kind_of(name, values)?;
            let id = if let Some(id) = names.iter().position(|(h, ..)| *h == handle) {
                if names[id].1 != *name || names[id].2 != kind {
                    return Err(format!(
                        "block property {name} {values:?}: handle {handle} has another name or \
                         value type; add an entry to NAMED"
                    ));
                }
                id
            } else {
                names.push((handle, name.clone(), kind.clone()));
                names.len() - 1
            };
            of_property.push(id);
            if let Kind::Enum(ty) = &kind {
                let i = if let Some(i) = enums.iter().position(|(t, _)| t == ty) {
                    i
                } else {
                    enums.push((ty.clone(), Vec::new()));
                    enums.len() - 1
                };
                for v in values {
                    if !enums[i].1.contains(v) {
                        enums[i].1.push(v.clone());
                    }
                }
            }
        }
        if names.len() > usize::from(u8::MAX) {
            return Err("more than 255 block property handles".into());
        }
        let mut ordinals = Vec::new();
        let mut first = Vec::new();
        for ((_, values), &id) in props.iter().zip(&of_property) {
            let ords = values
                .iter()
                .map(|v| match &names[id].2 {
                    Kind::Bool => Some(u8::from(v == "true")),
                    Kind::Int => v.parse::<u8>().ok(),
                    Kind::Direction => DIRECTIONS.iter().position(|d| d == v).map(|i| i as u8),
                    Kind::Axis => AXES.iter().position(|a| a == v).map(|i| i as u8),
                    Kind::Enum(ty) => enums
                        .iter()
                        .find(|(t, _)| t == ty)
                        .and_then(|(_, all)| all.iter().position(|x| x == v))
                        .map(|i| i as u8),
                })
                .collect::<Option<Vec<u8>>>()
                .ok_or("block property value without an ordinal")?;
            if names[id].2 == Kind::Int && ords.windows(2).any(|w| w[1] != w[0] + 1) {
                return Err(format!(
                    "integer property {} is not contiguous",
                    names[id].0
                ));
            }
            first.push(ords.first().copied().unwrap_or(0));
            ordinals.push(ords);
        }
        Ok(Self {
            of_property,
            names,
            enums,
            ordinals,
            first,
        })
    }

    /// The `slots` literal of a block with the distinct properties `pidx` (Vanilla's order).
    pub(super) fn slots(&self, props: &[(String, Vec<String>)], pidx: &[usize]) -> Result<String> {
        let mut out = Vec::new();
        for (i, &p) in pidx.iter().enumerate() {
            let mut stride: u32 = 1;
            for &q in &pidx[i + 1..] {
                stride *= props[q].1.len() as u32;
            }
            let count = props[p].1.len() as u32;
            let stride = u16::try_from(stride).map_err(|_| "state stride above u16")?;
            let count = u8::try_from(count).map_err(|_| "more than 255 property values")?;
            out.push(format!(
                "PropertySlot::new({}, {p}, {}, {count}, {stride})",
                self.of_property[p], self.first[p]
            ));
        }
        Ok(out.join(", "))
    }

    /// The `ordinals` and `indices` fields of the `PropertyInfo` of distinct property `p`.
    pub(super) fn tables(&self, p: usize) -> String {
        let ords = &self.ordinals[p];
        let len = ords.iter().max().map_or(0, |m| usize::from(*m) + 1);
        let mut indices = vec![u8::MAX; len];
        for (i, &o) in ords.iter().enumerate() {
            indices[usize::from(o)] = i as u8;
        }
        format!(
            "ordinals: &[{}], indices: &[{}]",
            super::join(ords),
            super::join(&indices)
        )
    }

    /// The `property` module (handles), the handle names and the value enums.
    pub(super) fn write(&self, o: &mut String) {
        o.push_str(
            "/// Typed handles of the block state properties (`BlockStateProperties`): \
             `state.get(property::FACING)`.\npub mod property {\n    \
             use super::values;\n    use crate::block::{Axis, Property};\n    \
             use hybrid_base::Direction;\n",
        );
        for (id, (handle, name, kind)) in self.names.iter().enumerate() {
            let module = if matches!(kind, Kind::Enum(_)) {
                "values::"
            } else {
                ""
            };
            let _ = writeln!(
                o,
                "    /// `{name}`.\n    pub const {handle}: Property<{module}{}> = Property::new({id});",
                kind.rust()
            );
        }
        o.push_str("}\n\n");
        let _ = writeln!(
            o,
            "/// Property name of each handle.\npub static HANDLE_NAMES: [&str; {}] = [{}];\n",
            self.names.len(),
            self.names
                .iter()
                .map(|(_, n, _)| format!("{n:?}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        o.push_str(
            "/// The value types of the enum-valued block state properties.\npub mod values {\n",
        );
        for (ty, values) in &self.enums {
            let _ = writeln!(
                o,
                "/// Values of a block state property, in Vanilla's order.\n\
                 #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]\n\
                 #[repr(u8)]\npub enum {ty} {{"
            );
            for v in values {
                let _ = writeln!(o, "    {},", super::camel(v));
            }
            let _ = writeln!(
                o,
                "}}\n\nimpl {ty} {{\n    /// Every value, by ordinal.\n    pub const ALL: [Self; {}] = [{}];\n\n    \
                 /// The serialized name.\n    pub const fn name(self) -> &'static str {{\n        match self {{",
                values.len(),
                values
                    .iter()
                    .map(|v| format!("Self::{}", super::camel(v)))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            for v in values {
                let _ = writeln!(o, "            Self::{} => {v:?},", super::camel(v));
            }
            let _ = writeln!(
                o,
                "        }}\n    }}\n\n    /// The value with serialized name `name`.\n    \
                 pub fn from_name(name: &str) -> Option<Self> {{\n        \
                 Self::ALL.into_iter().find(|v| v.name() == name)\n    }}\n}}\n\n\
                 crate::block::ordinal_value!({ty});\n"
            );
        }
        o.push_str("}\n\n");
    }
}
