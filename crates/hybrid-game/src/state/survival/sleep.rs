/// `SleepStatus`: the players of a world that count and those asleep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SleepStatus {
    pub(crate) active: i32,
    pub(crate) sleeping: i32,
}
