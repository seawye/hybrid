use hybrid_item::effect::MobEffect;
use hybrid_nbt::Tag;

/// The live data of a beacon.
#[derive(Clone, Debug, PartialEq)]
pub struct Beacon {
    /// `primaryPower`.
    pub primary: Option<MobEffect>,
    /// `secondaryPower`.
    pub secondary: Option<MobEffect>,
    /// `levels`: the pyramid tiers below it (0–4).
    pub levels: i32,
    /// `lastCheckY`.
    pub(crate) last_check_y: i32,
    /// Sections of the beam being checked (only whether the beam is clear matters here).
    pub(crate) checking_sections: u32,
    /// `beamSections`: the sections of the last full check.
    pub(crate) beam_sections: u32,
    /// `CustomName`.
    pub custom_name: Option<hybrid_protocol::text::Component>,
    /// `lock` (`LockCode`).
    pub lock: Option<Tag>,
    /// Paper's effect range (`Paper.Range`, a plugin's), `None`: Vanilla's by the levels.
    pub range: Option<f64>,
}

/// The live data of a conduit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conduit {
    /// `isActive`.
    pub active: bool,
    /// `isHunting`.
    pub hunting: bool,
    /// `effectBlocks`: the frame blocks found by the last shape check.
    pub frame: u32,
    /// `destroyTarget`: the UUID of the hunted mob.
    pub target: Option<u128>,
    /// `nextAmbientSoundActivation`.
    pub(crate) next_ambient: i64,
    /// `tickCount`.
    pub(crate) tick_count: i32,
}
