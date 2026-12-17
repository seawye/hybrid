/// The block tag a dimension's `infiniburn` names: blocks fire burns on forever. Vanilla's
/// three tags read the shared block tags; any other tag is looked up in the data packs' tags.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Infiniburn {
    #[default]
    Overworld,
    Nether,
    End,
    /// Another block tag (with namespace, without `#`).
    Tag(Box<str>),
}
