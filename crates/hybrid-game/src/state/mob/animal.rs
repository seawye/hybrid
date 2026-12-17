/// `InteractionResult`, as far as the server acts on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    Pass,
    /// Handled; the player swings its arm.
    Success,
    /// Handled without a swing.
    Consume,
}
