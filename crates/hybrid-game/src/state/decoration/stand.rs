use hybrid_nbt::Tag;
use hybrid_world::entity::Pose;

/// The kind state of an armor stand or mannequin (in [`crate::mob::fam::Ext::Decor`]).
#[derive(Clone, Debug, PartialEq, hybrid_macros::CutTracked)]
pub struct State {
    /// `DATA_CLIENT_FLAGS`.
    pub flags: u8,
    /// `DATA_*_POSE`.
    pub pose: [[f32; 3]; 6],
    /// `disabledSlots`.
    pub disabled_slots: i32,
    /// `lastHit` (game time).
    pub last_hit: i64,
    /// `isCustomNameVisible`.
    pub name_visible: bool,
    /// `Invisible` as read (`ArmorStand.invisible`).
    pub invisible: bool,
    /// `Glowing` and `NoGravity` as read, for the entity's flags once it is spawned.
    pub glowing: bool,
    pub no_gravity: bool,
    /// Mannequin: `DATA_PROFILE` as NBT (`ResolvableProfile.CODEC`).
    #[cut(state = "a player profile")]
    pub profile: Tag,
    /// Mannequin: `DATA_PLAYER_MODE_CUSTOMISATION`.
    pub layers: u8,
    /// Mannequin: the main arm is the right one.
    pub right_handed: bool,
    /// Mannequin: `DATA_IMMOVABLE`.
    pub immovable: bool,
    /// Mannequin: `description` (`None`: the default label).
    #[cut(state = "a text component")]
    pub description: Option<Tag>,
    /// Mannequin: `hide_description`.
    pub hide_description: bool,
    /// Mannequin: the stored pose.
    pub mannequin_pose: Pose,
}
