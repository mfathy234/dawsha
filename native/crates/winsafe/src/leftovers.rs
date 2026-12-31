//! Ends what a terminal session or a gone supervisor left running on a Mac. Windows does both by itself: closing the
//! console ends the programs attached to it, and the supervisor's job ends the detached ones with the supervisor.

use std::time::SystemTime;

/// The variable that tells which supervisor a program was started under.
pub const MARK: &str = "DAWSHA_SUPERVISOR";

/// This process's mark, for the environment of what it starts: its pid and start time. None on Windows, where no mark is
/// needed.
#[cfg(unix)]
pub fn own_mark() -> Option<String> {
    crate::unix_processes::own_mark()
}

/// Elsewhere nothing is marked.
#[cfg(not(unix))]
pub fn own_mark() -> Option<String> {
    None
}

/// Ends the programs still in the terminal session of `leader`, a program that was seen to end at `ended`, whether or
/// not they listen to a hang-up. `ended` tells this session from a later one with the same number. One that left for a
/// session of its own stays, like a program without a console on Windows. Says whether all are gone; apps and Dawsha's
/// own programs are never ended.
#[cfg(unix)]
pub fn end_session(leader: u32, ended: SystemTime) -> bool {
    crate::unix_processes::end_session(leader, ended)
}

/// Elsewhere the system does it.
#[cfg(not(unix))]
pub fn end_session(_leader: u32, _ended: SystemTime) -> bool {
    true
}

/// Ends every program that carries this process's mark, and what those started.
#[cfg(unix)]
pub fn end_own() -> bool {
    crate::unix_processes::end_own()
}

/// Elsewhere the system does it.
#[cfg(not(unix))]
pub fn end_own() -> bool {
    true
}

/// Ends every program whose mark names a process that no longer runs, and what those started.
#[cfg(unix)]
pub fn end_left_over() -> bool {
    crate::unix_processes::end_left_over()
}

/// Elsewhere nothing is left over.
#[cfg(not(unix))]
pub fn end_left_over() -> bool {
    true
}
