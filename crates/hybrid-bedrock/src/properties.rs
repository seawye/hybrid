//! Entity properties: named values of an entity type that the Bedrock client's models and
//! animations read (`query.property`).
//!
//! The client learns the properties of each type at join ([`sync_packets`], `sync_actor_property`)
//! and gets an entity's values, addressed by their position in that definition, with its other
//! data ([`Mob::write`]). One row of [`MOBS`] describes a mob: its properties, the Java entity
//! data they come from and how they follow from the Java state. Names and types are those of
//! Mojang's vanilla behavior pack; properties nothing visible depends on are left out.

use crate::entity::SCARED;
use crate::version::{P26_70, Version};
use crate::{io, nbt};
use hybrid_data::item::ids as items;
use hybrid_protocol::item::ItemStack;

/// Most properties of one mob, and most Java entity data values they come from.
const MAX: usize = 3;

/// The property values of an entity in the order of its definition: a flag, an int or the
/// position in the list of an enum. 0 is the default of every property.
pub type Values = [i32; MAX];

/// The Java entity data values of an entity at the indices in [`Mob::data`] (`None`: not sent,
/// the Java default).
pub type JavaData = [Option<i32>; MAX];

/// What the property values of an entity follow from.
#[derive(Debug, Default)]
pub struct State<'a> {
    pub data: JavaData,
    /// By Java equipment slot.
    pub equipment: &'a [ItemStack],
    /// The gesture of an entity event is showing (an armadillo peeks, a creaking sways).
    pub gesture: bool,
}

impl State<'_> {
    fn item(&self, slot: usize) -> u16 {
        self.equipment
            .get(slot)
            .filter(|s| !s.is_empty())
            .map_or(items::AIR.0, |s| s.item)
    }
}

#[derive(Debug)]
enum Kind {
    Bool,
    Int { min: i32, max: i32 },
    Enum(&'static [&'static str]),
}

/// The properties of a mob (the same name on both editions).
#[derive(Debug)]
pub struct Mob {
    name: &'static str,
    /// The first protocol with these properties.
    since: i32,
    /// The indices of the Java entity data the properties come from.
    data: &'static [u8],
    properties: &'static [(&'static str, Kind)],
    values: fn(&State<'_>) -> Values,
}

const CLIMATES: &[&str] = &["temperate", "warm", "cold"];
const CLIMATE: &[(&str, Kind)] = &[("minecraft:climate_variant", Kind::Enum(CLIMATES))];

/// `EquipmentSlot` ids.
const MAIN_HAND: usize = 0;
const BODY: usize = 6;
const SADDLE: usize = 7;

static MOBS: &[Mob] = &[
    Mob {
        name: "minecraft:armadillo",
        since: 0,
        data: &[18],
        properties: &[(
            "minecraft:armadillo_state",
            Kind::Enum(&[
                "unrolled",
                "rolled_up",
                "rolled_up_peeking",
                "rolled_up_relaxing",
                "rolled_up_unrolling",
            ]),
        )],
        // `ArmadilloState`: idle, rolling, scared, unrolling.
        values: |s| {
            let state = match s.data[0] {
                Some(SCARED) if s.gesture => 2,
                Some(1 | SCARED) => 1,
                Some(3) => 4,
                _ => 0,
            };
            [state, 0, 0]
        },
    },
    Mob {
        name: "minecraft:bee",
        since: 0,
        data: &[18],
        properties: &[("minecraft:has_nectar", Kind::Bool)],
        values: |s| [i32::from(s.data[0].is_some_and(|f| f & 8 != 0)), 0, 0],
    },
    Mob {
        name: "minecraft:chicken",
        since: 0,
        data: &[18],
        properties: CLIMATE,
        values: |s| climate(s, "minecraft:chicken_variant"),
    },
    Mob {
        name: "minecraft:cow",
        since: 0,
        data: &[18],
        properties: CLIMATE,
        values: |s| climate(s, "minecraft:cow_variant"),
    },
    Mob {
        name: "minecraft:pig",
        since: 0,
        data: &[19],
        properties: CLIMATE,
        values: |s| climate(s, "minecraft:pig_variant"),
    },
    Mob {
        // Java shows a thrown egg as its item.
        name: "minecraft:egg",
        since: 0,
        data: &[8],
        properties: CLIMATE,
        values: |s| {
            let item = s.data[0].and_then(|i| u16::try_from(i).ok());
            let climate = match item {
                Some(i) if i == items::BROWN_EGG.0 => 1,
                Some(i) if i == items::BLUE_EGG.0 => 2,
                _ => 0,
            };
            [climate, 0, 0]
        },
    },
    Mob {
        name: "minecraft:copper_golem",
        since: 0,
        data: &[16, 17],
        properties: &[
            (
                "minecraft:oxidation_level",
                Kind::Enum(&["unoxidized", "exposed", "weathered", "oxidized"]),
            ),
            (
                "minecraft:chest_interaction",
                Kind::Enum(&["none", "take", "take_fail", "put", "put_fail"]),
            ),
            ("minecraft:has_flower", Kind::Bool),
        ],
        // `WeatherState` and `CopperGolemState` have the order of the Bedrock enums.
        values: |s| {
            [
                s.data[0].filter(|v| (0..4).contains(v)).unwrap_or(0),
                s.data[1].filter(|v| (0..5).contains(v)).unwrap_or(0),
                i32::from(s.item(SADDLE) == items::POPPY.0),
            ]
        },
    },
    Mob {
        name: "minecraft:creaking",
        since: 0,
        // Can move, active, tearing down.
        data: &[16, 17, 18],
        properties: &[
            (
                "minecraft:creaking_swaying_ticks",
                Kind::Int { min: 0, max: 6 },
            ),
            (
                "minecraft:creaking_state",
                Kind::Enum(&[
                    "neutral",
                    "hostile_observed",
                    "hostile_unobserved",
                    "twitching",
                    "crumbling",
                ]),
            ),
        ],
        values: |s| {
            let set = |v: Option<i32>, default| v.map_or(default, |v| v != 0);
            let state = if set(s.data[2], false) {
                3
            } else if !set(s.data[1], false) {
                0
            } else if set(s.data[0], true) {
                2
            } else {
                1
            };
            [i32::from(s.gesture), state, 0]
        },
    },
    Mob {
        // The two Java variants: `temperate` and `warm`.
        name: "minecraft:zombie_nautilus",
        since: 0,
        data: &[21],
        properties: &[("minecraft:variant", Kind::Enum(&["default", "coral"]))],
        values: |s| {
            let [climate, ..] = climate(s, "minecraft:zombie_nautilus_variant");
            [i32::from(climate == 1), 0, 0]
        },
    },
    Mob {
        // The archetype only matters to the client's own sounds, which it does not play here:
        // any but `none` shows the swallowed block. (`cold`, new in 1.26.70, is left out.)
        name: "minecraft:sulfur_cube",
        since: 0,
        data: &[],
        properties: &[(
            "minecraft:sulfur_cube_archetype",
            Kind::Enum(&[
                "none",
                "bouncy",
                "regular",
                "slow_bouncy",
                "slow_flat",
                "fast_flat",
                "light",
                "fast_sliding",
                "slow_sliding",
                "sticky",
                "high_resistance",
                "explosive",
                "hot",
            ]),
        )],
        values: |s| {
            let filled = s.item(BODY) != items::AIR.0;
            [if filled { 2 } else { 0 }, 0, 0]
        },
    },
    Mob {
        name: "minecraft:frostbite",
        since: P26_70,
        data: &[],
        properties: &[("minecraft:is_ranged_mode", Kind::Bool)],
        values: |s| [i32::from(s.item(MAIN_HAND) == items::ICE_BALL.0), 0, 0],
    },
];

/// The `climate_variant` of a Java variant holder (`temperate` for those Bedrock lacks).
fn climate(s: &State<'_>, registry: &str) -> Values {
    use hybrid_protocol::components_nbt::RegistryNames;
    let name = s.data[0].and_then(|v| {
        hybrid_protocol::item::InstalledRegistries.entry_name(registry, usize::try_from(v).ok()?)
    });
    [name.map_or(0, |n| climate_id(&n)), 0, 0]
}

fn climate_id(java: &str) -> i32 {
    let name = java.strip_prefix("minecraft:").unwrap_or(java);
    let climate = CLIMATES.iter().position(|c| *c == name);
    climate.and_then(|i| i32::try_from(i).ok()).unwrap_or(0)
}

/// The mob of a Java entity type, if it has properties.
pub fn mob(java: &str) -> Option<&'static Mob> {
    MOBS.iter().find(|m| m.name == java)
}

/// The bodies of the `sync_actor_property` packets a client of `v` gets at join.
pub fn sync_packets(v: &Version) -> impl Iterator<Item = Vec<u8>> {
    MOBS.iter().filter(|m| m.known(v)).map(Mob::definition)
}

impl Mob {
    /// Whether clients of `v` have the properties.
    pub fn known(&self, v: &Version) -> bool {
        v.protocol >= self.since
    }

    /// Records the Java entity data value at `index` if the properties need it.
    pub fn read(&self, data: &mut JavaData, index: u8, value: i32) {
        if let Some(i) = self.data.iter().position(|d| *d == index)
            && let Some(d) = data.get_mut(i)
        {
            *d = Some(value);
        }
    }

    /// Whether the properties follow from the Java entity data at `index`.
    #[cfg(test)]
    pub fn reads(&self, index: u8) -> bool {
        self.data.contains(&index)
    }

    /// The property values of an entity.
    pub fn values(&self, state: &State<'_>) -> Values {
        (self.values)(state)
    }

    /// Writes the values of an entity (`EntityProperties`: the ints, then the floats).
    pub fn write(&self, values: &Values, out: &mut Vec<u8>) {
        io::write_len(out, self.properties.len());
        for (i, v) in (0u32..).zip(values.iter().take(self.properties.len())) {
            io::write_varu32(out, i);
            io::write_vari32(out, *v);
        }
        io::write_len(out, 0);
    }

    fn definition(&self) -> Vec<u8> {
        let properties: Vec<nbt::Compound> = self
            .properties
            .iter()
            .map(|(name, kind)| {
                let mut c = nbt::Compound::default();
                c.string("name", name);
                match kind {
                    Kind::Int { min, max } => c.int("type", 0).int("min", *min).int("max", *max),
                    Kind::Bool => c.int("type", 2),
                    Kind::Enum(values) => c.int("type", 3).strings("enum", values),
                };
                c
            })
            .collect();
        nbt::Compound::default()
            .compounds("properties", &properties)
            .string("type", self.name)
            .root()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_the_java_state() {
        let values = |name: &str, data: &[i32], gesture: bool| {
            let mut state = State {
                gesture,
                ..State::default()
            };
            for (d, v) in state.data.iter_mut().zip(data) {
                *d = Some(*v);
            }
            mob(name).map(|m| m.values(&state))
        };
        let armadillo = |state, peeks| values("minecraft:armadillo", &[state], peeks);
        assert_eq!(armadillo(0, true), Some([0; 3]));
        assert_eq!(armadillo(1, false), Some([1, 0, 0]));
        assert_eq!(armadillo(2, false), Some([1, 0, 0]));
        assert_eq!(armadillo(2, true), Some([2, 0, 0]));
        assert_eq!(armadillo(3, true), Some([4, 0, 0]));
        let creaking = |data: &[i32], sways| values("minecraft:creaking", data, sways);
        assert_eq!(creaking(&[], true), Some([1, 0, 0]));
        assert_eq!(creaking(&[0, 1], false), Some([0, 1, 0]));
        assert_eq!(creaking(&[1, 1], false), Some([0, 2, 0]));
        assert_eq!(creaking(&[0, 1, 1], false), Some([0, 3, 0]));
        assert_eq!(
            values("minecraft:copper_golem", &[3, 9], false),
            Some([3, 0, 0])
        );
        assert_eq!(climate_id("minecraft:temperate"), 0);
        assert_eq!(climate_id("minecraft:warm"), 1);
        assert_eq!(climate_id("minecraft:cold"), 2);
        assert_eq!(climate_id("custom:mossy"), 0);
    }

    #[test]
    fn definitions_match_the_client() {
        let known = crate::entity_types();
        for m in MOBS {
            assert!(known.contains(m.name), "{}", m.name);
            assert!(m.properties.len() <= MAX && m.data.len() <= MAX);
        }
        let oldest = sync_packets(Version::oldest()).count();
        assert_eq!(oldest + 1, MOBS.len(), "frostbite came with 1.26.70");
        assert_eq!(sync_packets(Version::latest()).count(), MOBS.len());
        let bee = mob("minecraft:bee").map(Mob::definition);
        let mut expected = vec![10, 0, 9, 10];
        expected.extend_from_slice(b"properties\x0a\x02\x08\x04name\x14minecraft:has_nectar");
        expected.extend_from_slice(b"\x03\x04type\x04\x00\x08\x04type\x0dminecraft:bee\x00");
        assert_eq!(bee, Some(expected));
    }
}
