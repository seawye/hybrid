use hybrid_base::BlockPos;

/// A structure search as plugins see it before it runs (`STRUCTURES_LOCATE`, Paper's
/// `StructuresLocateEvent`): they may cancel it, change what it searches or give its result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StructuresLocate {
    /// Where the search starts.
    pub origin: BlockPos,
    /// The structures searched (their ids); changeable.
    pub structures: Vec<String>,
    /// How far it goes; changeable.
    pub radius: i32,
    /// Only unreferenced starts; changeable.
    pub find_unexplored: bool,
    /// Cancelled: nothing is found.
    pub cancelled: bool,
    /// The result a handler gave in place of the search: position and structure id.
    pub result: Option<(BlockPos, String)>,
}
