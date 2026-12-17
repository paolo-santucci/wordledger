//! What the dashboard view asks of its model.

/// One place up or down in the order of the cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Earlier,
    Later,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Opens or closes the order of the cards (V131).
    Arrange(bool),
    /// Moves the card at this position of the shown order.
    Move(usize, Step),
    /// Back to the backend's own order.
    Reset,
    /// Reads the figures again.
    Retry,
    /// The next step of an empty dashboard.
    OpenJobs,
}
