use hybrid_base::BlockPos;
use hybrid_nbt::Compound;

/// `BeehiveBlockEntity.Occupant` with its live `ticksInHive` (`BeeData`).
#[derive(Clone, Debug, PartialEq)]
pub struct Occupant {
    /// `entity_data`: the saved entity, with its `id`.
    pub entity_data: Compound,
    pub ticks_in_hive: i32,
    pub min_ticks_in_hive: i32,
}

/// The data of a `BeehiveBlockEntity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Beehive {
    /// `stored`, in the order the bees came in.
    pub stored: Vec<Occupant>,
    /// `savedFlowerPos`.
    pub flower_pos: Option<BlockPos>,
    /// Paper's `maxBees` (`Bukkit.MaxEntities`, a plugin's), `None`: [`MAX_OCCUPANTS`].
    pub max: Option<usize>,
}
