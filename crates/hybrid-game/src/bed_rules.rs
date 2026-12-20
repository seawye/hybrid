use crate::state::Level;
pub use crate::state::block::bed::{BedRule, PlayerBlockUse, When};
use serde_json::Value;
use hybrid_base::{BlockPos, Direction};
use hybrid_data::block::property::{FACING, PART};
use hybrid_data::block::values::BedPart;
use hybrid_data::block::{BlockKind, BlockState};
use hybrid_protocol::text::Component;

impl When {
    fn parse(v: Option<&Value>) -> Option<When> {
        match v?.as_str()? {
            "always" => Some(When::Always),
            "when_dark" => Some(When::WhenDark),
            "never" => Some(When::Never),
            _ => None,
        }
    }

    /// `Rule.test(level)` with `dark` as `isDarkOutside`.
    pub fn test(self, dark: bool) -> bool {
        match self {
            When::Always => true,
            When::WhenDark => dark,
            When::Never => false,
        }
    }
}

impl BedRule {
    /// `BedRule.CAN_SLEEP_WHEN_DARK`, the default of `gameplay/bed_rule`.
    pub fn can_sleep_when_dark() -> BedRule {
        BedRule {
            can_sleep: When::WhenDark,
            can_set_spawn: When::Always,
            destroy_on_use: false,
            destroy_on_leave: false,
            error_message: Some(Component::translatable(
                "block.minecraft.bed.no_sleep",
                vec![],
            )),
        }
    }

    /// `BedRule.DESTROY_ON_LEAVE`, the default of `gameplay/straw_bed_rule`.
    pub fn destroy_on_leave() -> BedRule {
        BedRule {
            can_sleep: When::WhenDark,
            can_set_spawn: When::Never,
            destroy_on_use: false,
            destroy_on_leave: true,
            error_message: Some(Component::translatable(
                "block.minecraft.bed.no_sleep",
                vec![],
            )),
        }
    }

    /// `BedRule.CODEC`; `None` when a required field is missing.
    pub fn from_json(v: &Value) -> Option<BedRule> {
        let flag = |key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(false);
        Some(BedRule {
            can_sleep: When::parse(v.get("can_sleep"))?,
            can_set_spawn: When::parse(v.get("can_set_spawn"))?,
            destroy_on_use: flag("destroy_on_use"),
            destroy_on_leave: flag("destroy_on_leave"),
            error_message: v.get("error_message").map(Component::from_json),
        })
    }
}

/// `Level.isDarkOutside`: no fixed time and a sky darkened by 4 or more.
pub fn is_dark_outside(level: &Level) -> bool {
    level.spawner_env.env.is_dark_outside()
}

/// `instanceof AbstractBedBlock`.
pub fn is_bed(state: BlockState) -> bool {
    matches!(
        state.block().info().kind,
        BlockKind::BedBlock | BlockKind::StrawBedBlock
    )
}

/// A straw bed (`StrawBedBlock`).
pub fn is_straw_bed(state: BlockState) -> bool {
    state.block().info().kind == BlockKind::StrawBedBlock
}

/// `getBedRule(level, pos)`: the `bed_rule` (`straw_bed_rule`) attribute at `pos` for this
/// kind of bed; the dimension's rule where nothing else changes it.
pub fn bed_rule(level: &Level, state: BlockState, pos: BlockPos) -> std::borrow::Cow<'_, BedRule> {
    use hybrid_gamedata::environment::{Discrete, attr};
    let straw = is_straw_bed(state);
    let attribute = if straw {
        attr::STRAW_BED_RULE
    } else {
        attr::BED_RULE
    };
    if let Some(Discrete::Record(v)) =
        level.attribute_at(attribute, crate::game_events::center(pos))
        && let Some(rule) = BedRule::from_json(&v)
    {
        return std::borrow::Cow::Owned(rule);
    }
    std::borrow::Cow::Borrowed(if straw {
        &level.settings.straw_bed_rule
    } else {
        &level.settings.bed_rule
    })
}

/// `RespawnAnchorBlock.canSetSpawn`: the `respawn_anchor_works` attribute at `pos`.
pub fn respawn_anchor_works(level: &Level, pos: BlockPos) -> bool {
    use hybrid_gamedata::environment::{Discrete, attr};
    match level.attribute_at(attr::RESPAWN_ANCHOR_WORKS, crate::game_events::center(pos)) {
        Some(Discrete::Bool(b)) => b,
        _ => level.settings.respawn_anchor_works,
    }
}

/// The bed's `facing`.
pub fn facing(state: BlockState) -> Direction {
    state.get(FACING).unwrap_or(Direction::North)
}

pub(crate) fn is_head(state: BlockState) -> bool {
    state.get(PART) == Some(BedPart::Head)
}

/// `getConnectedDirection`: from this half towards the other.
pub fn connected_direction(state: BlockState) -> Direction {
    let facing = facing(state);
    if is_head(state) {
        facing.opposite()
    } else {
        facing
    }
}

pub(crate) fn relative(pos: BlockPos, d: Direction) -> BlockPos {
    let [x, y, z] = d.normal();
    pos.offset(x, y, z)
}

/// `AbstractBedBlock.getSleepHeight`: the top of the bed's shape (a straw bed's head lies on
/// its foot).
pub fn sleep_height(level: &Level, state: BlockState, pos: BlockPos) -> Option<f64> {
    if !is_bed(state) {
        return None;
    }
    let shape_top = |s: BlockState| s.outline_shape().iter().map(|b| b[4]).reduce(f64::max);
    if is_straw_bed(state) && is_head(state) {
        let laying = level.block(relative(pos, connected_direction(state)));
        if laying.block() != state.block() || is_head(laying) {
            return None;
        }
        return shape_top(laying);
    }
    shape_top(state)
}
