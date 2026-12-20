//! The work behind the Session tab: reading a session's log and working out the files it wrote. It runs on a background task,
//! so the window never waits for the log.

use crate::session_outputs::{session_outputs, SessionOutput};
use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogRequest, LogResult};
use dawsha_timeline::session_timeline::timeline_tail;

/// The sentence shown when the agents' folders cannot be found.
const NO_HOME: &str = "Could not find your home folder.";

/// Reads the files the session in `request` wrote. Without a request there is no session log, so nothing is listed.
pub fn load_outputs(
    homes: Option<&SessionHomes>,
    request: Option<LogRequest>,
) -> Result<Vec<SessionOutput>, String> {
    let Some(request) = request else {
        return Ok(Vec::new());
    };
    let homes = homes.ok_or_else(|| NO_HOME.to_string())?;
    let mut tail = timeline_tail(log_locator(homes.clone()));
    match tail.read(&request, None) {
        LogResult::Loaded { value, .. } => Ok(session_outputs(&value, &request.folder)),
        LogResult::Unchanged | LogResult::NoSession => Ok(Vec::new()),
    }
}
