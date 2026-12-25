//! What happens to work whose checks failed: back once to the same agent, then once to the hard agent, then the person
//! is told.

/// What the next step is after a failed round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// The same session gets the failure.
    SameAgain,
    /// A session of the hard agent takes over the worktree.
    Harder,
    GiveUp,
}

/// `attempts` is how many rounds have been started, the failed one included.
pub fn after_failure(attempts: u32) -> Next {
    match attempts {
        0 | 1 => Next::SameAgain,
        2 => Next::Harder,
        _ => Next::GiveUp,
    }
}
