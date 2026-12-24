//! Reads each idle agent's log for a usage limit at its end. A log is read again only after it changed.

use crate::carry_on::Stop;
use crate::chat_log::agent_name;
use dawsha_chat::follow::Follower;
use dawsha_chat::{NoticeKind, Turn};
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::is_local;
use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How much of a log is parsed: its start and its end, half each.
const READ_BYTES: usize = 256 * 1024;

pub type Seen = HashMap<PathBuf, (u64, SystemTime, Option<Stop>)>;

#[derive(Debug, Clone)]
pub struct Stops {
    /// Each session with the conversation read for it and what its log ends with.
    pub sessions: Vec<(SessionId, String, Option<Stop>)>,
    pub seen: Seen,
}

/// The usage limit the log ends with, whether or not its reset has passed.
pub fn stop_in(turns: &[Turn]) -> Option<Stop> {
    let notices = turns.iter().rev().take_while(|turn| turn.role == "notice");
    let mut limits = notices.filter_map(|turn| match turn.notice {
        Some(NoticeKind::Limit { resets_at }) => Some(resets_at),
        _ => None,
    });
    let first = limits.next()?;
    let resets_at = first.or_else(|| limits.find_map(|at| at));
    let worked = turns
        .iter()
        .rev()
        .skip_while(|turn| turn.role == "notice")
        .take_while(|turn| turn.role != "user")
        .any(|turn| turn.role != "notice");
    Some(Stop { resets_at, worked })
}

pub fn read(homes: &SessionHomes, asked: Vec<(SessionId, LogRequest)>, mut seen: Seen) -> Stops {
    let mut locate = log_locator(homes.clone());
    let mut sessions = Vec::new();
    for (session, request) in asked {
        let Some(agent_id) = request.session_id.clone() else {
            continue;
        };
        let Some(path) = locate(&request).filter(|path| is_local(path)) else {
            continue;
        };
        let Some((size, modified)) = stamp(&path) else {
            continue;
        };
        let known = seen.get(&path).filter(|k| k.0 == size && k.1 == modified);
        let stop = match known {
            Some(known) => known.2,
            None => {
                let Some(stop) = stop_of(&request, &path) else {
                    continue;
                };
                seen.insert(path, (size, modified, stop));
                stop
            }
        };
        sessions.push((session, agent_id, stop));
    }
    Stops { sessions, seen }
}

fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let data = std::fs::metadata(path).ok()?;
    Some((data.len(), data.modified().ok()?))
}

/// None when the log could not be read, which is tried again.
fn stop_of(request: &LogRequest, path: &Path) -> Option<Option<Stop>> {
    let agent = agent_name(request.agent);
    let mut log = Follower::new(agent, &request.folder, path, READ_BYTES);
    log.refresh().ok()?;
    let mut stop = stop_in(log.turns());
    if request.agent == LogAgent::Codex {
        if codex_finished(log.turns()) {
            return Some(None);
        }
        if let Some(stop) = stop.as_mut().filter(|stop| stop.resets_at.is_none()) {
            stop.resets_at = codex_reset(path);
        }
    }
    Some(stop)
}

/// Codex also logs a full window after a reply that used up the last of it. That reply is complete, so there is
/// nothing to carry on: no refusal was logged and its last row is the answer.
pub fn codex_finished(turns: &[Turn]) -> bool {
    let refused = turns
        .iter()
        .rev()
        .take_while(|turn| turn.role == "notice")
        .any(|turn| turn.notice == Some(NoticeKind::Limit { resets_at: None }));
    let last = turns.iter().rev().find(|turn| turn.role != "notice");
    !refused && last.is_some_and(|turn| turn.role == "assistant")
}

/// Codex words its refusal without a time; the full window in the same log has it.
fn codex_reset(path: &Path) -> Option<i64> {
    let mut file = std::fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(READ_BYTES as u64)))
        .ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    dawsha_agents::codex_limits::parse_codex_limits(&String::from_utf8_lossy(&bytes))?
        .windows
        .iter()
        .filter(|window| window.percent >= 100.0)
        .filter_map(|window| window.resets_at)
        .max()
}
