//! Vanilla `Direction` methods and conversions that `hybrid_base` does not have.

use hybrid_base::Direction;
use hybrid_base::jcast;

use crate::Axis;

/// The four horizontal directions in 2D data order (`Direction.Plane.HORIZONTAL` iterates
/// north, east, south, west; see [`crate::HORIZONTAL`]).
pub const BY_2D: [Direction; 4] = [
    Direction::South,
    Direction::West,
    Direction::North,
    Direction::East,
];

/// Vanilla `Direction` methods that `hybrid_base` does not have.
pub trait DirExt: Copy {
    fn axis(self) -> Axis;
    fn is_horizontal(self) -> bool;
    fn is_vertical(self) -> bool;
    /// `getClockWise()` around Y (north → east → south → west). Vertical directions stay.
    fn clockwise(self) -> Direction;
    /// `getCounterClockWise()` around Y. Vertical directions stay.
    fn counter_clockwise(self) -> Direction;
    /// `get2DDataValue()`: south 0, west 1, north 2, east 3; -1 for vertical directions.
    fn data_2d(self) -> i32;
    /// `getAxisDirection() == POSITIVE`.
    fn is_positive(self) -> bool;
    /// The property value (`down`, `up`, `north`, …).
    fn name(self) -> &'static str;
    /// `getStepX/Y/Z`.
    fn step_x(self) -> i32;
    fn step_y(self) -> i32;
    fn step_z(self) -> i32;
    /// `toYRot()`.
    fn to_y_rot(self) -> f32;
}

impl DirExt for Direction {
    #[inline]
    fn axis(self) -> Axis {
        match self {
            Direction::Down | Direction::Up => Axis::Y,
            Direction::North | Direction::South => Axis::Z,
            Direction::West | Direction::East => Axis::X,
        }
    }

    #[inline]
    fn is_horizontal(self) -> bool {
        !self.is_vertical()
    }

    #[inline]
    fn is_vertical(self) -> bool {
        matches!(self, Direction::Down | Direction::Up)
    }

    #[inline]
    fn clockwise(self) -> Direction {
        match self {
            Direction::North => Direction::East,
            Direction::East => Direction::South,
            Direction::South => Direction::West,
            Direction::West => Direction::North,
            d => d,
        }
    }

    #[inline]
    fn counter_clockwise(self) -> Direction {
        match self {
            Direction::North => Direction::West,
            Direction::West => Direction::South,
            Direction::South => Direction::East,
            Direction::East => Direction::North,
            d => d,
        }
    }

    #[inline]
    fn data_2d(self) -> i32 {
        match self {
            Direction::South => 0,
            Direction::West => 1,
            Direction::North => 2,
            Direction::East => 3,
            _ => -1,
        }
    }

    #[inline]
    fn is_positive(self) -> bool {
        matches!(self, Direction::Up | Direction::South | Direction::East)
    }

    #[inline]
    fn name(self) -> &'static str {
        match self {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::North => "north",
            Direction::South => "south",
            Direction::West => "west",
            Direction::East => "east",
        }
    }

    #[inline]
    fn step_x(self) -> i32 {
        self.normal()[0]
    }

    #[inline]
    fn step_y(self) -> i32 {
        self.normal()[1]
    }

    #[inline]
    fn step_z(self) -> i32 {
        self.normal()[2]
    }

    #[inline]
    fn to_y_rot(self) -> f32 {
        jcast::i2f((self.data_2d() & 3) * 90)
    }
}

/// Parses a direction property value.
pub fn dir_from_name(name: &str) -> Option<Direction> {
    match name {
        "down" => Some(Direction::Down),
        "up" => Some(Direction::Up),
        "north" => Some(Direction::North),
        "south" => Some(Direction::South),
        "west" => Some(Direction::West),
        "east" => Some(Direction::East),
        _ => None,
    }
}

/// `Direction.from2DDataValue`.
#[inline]
pub fn from_2d(data: i32) -> Direction {
    BY_2D[(data % 4).unsigned_abs() as usize]
}

/// `Direction.fromYRot(double)`.
#[inline]
pub fn from_y_rot(y_rot: f64) -> Direction {
    from_2d(hybrid_base::math::floor(y_rot / 90.0 + 0.5) & 3)
}

/// `Direction.fromAxisAndDirection`.
#[inline]
pub fn from_axis(axis: Axis, positive: bool) -> Direction {
    match (axis, positive) {
        (Axis::X, true) => Direction::East,
        (Axis::X, false) => Direction::West,
        (Axis::Y, true) => Direction::Up,
        (Axis::Y, false) => Direction::Down,
        (Axis::Z, true) => Direction::South,
        (Axis::Z, false) => Direction::North,
    }
}

/// Java `Math.round(float)`.
#[inline]
pub fn round_f(f: f32) -> i32 {
    // `f + 0.5` is exact in double precision, so this is Java's floor(f + 0.5) without the
    // float rounding of the sum.
    jcast::d2i((f64::from(f) + 0.5).floor())
}

/// `RotationSegment.convertToSegment(float)`: 16 segments, 0 = north (south in degrees 0).
#[inline]
pub fn rotation_segment(degrees: f32) -> i32 {
    round_f(degrees * (16.0_f32 / 360.0_f32)) & 15
}

/// `RotationSegment.convertToSegment(Direction)`.
#[inline]
pub fn rotation_segment_dir(direction: Direction) -> i32 {
    if direction.is_vertical() {
        0
    } else {
        direction.data_2d() << 2
    }
}
