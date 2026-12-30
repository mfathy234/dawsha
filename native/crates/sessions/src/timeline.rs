//! Finds the log file of one session for the timeline's log reader, by its id. As in the Dawsha 1
//! app, a request without a plain id (letters, digits, `_`, `-`) finds nothing.

use crate::candidates::agy_transcript;
use crate::model::SessionHomes;
use dawsha_agents::claude::{project_slug, session_id};
use dawsha_agents::codex::rollout_id;
use dawsha_agents::scan::list_files;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// A locator for the timeline's log reader: it finds the log file a request names.
pub fn log_locator(homes: SessionHomes) -> impl FnMut(&LogRequest) -> Option<PathBuf> + 'static {
    move |request| locate(&homes, request)
}

fn locate(homes: &SessionHomes, request: &LogRequest) -> Option<PathBuf> {
    let id = request.session_id.as_deref()?;
    let plain = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !plain {
        return None;
    }
    locate_by_id(homes, request.agent, &request.folder, id)
}

fn locate_by_id(homes: &SessionHomes, agent: LogAgent, folder: &str, id: &str) -> Option<PathBuf> {
    match agent {
        LogAgent::Claude => {
            let name = format!("{id}.jsonl");
            session_id(&name)?;
            let path = homes.claude_projects.join(project_slug(folder)).join(name);
            path.is_file().then_some(path)
        }
        LogAgent::Codex => find_rollout(&homes.codex.join("sessions"), id),
        LogAgent::Agy => {
            let plain = !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            let path = agy_transcript(&homes.agy, id);
            (plain && path.is_file()).then_some(path)
        }
    }
}

/// Where each Codex log was found. A log stays where it was made, and finding it lists every folder there is.
fn found_rollouts() -> &'static Mutex<HashMap<(PathBuf, String), PathBuf>> {
    static FOUND: OnceLock<Mutex<HashMap<(PathBuf, String), PathBuf>>> = OnceLock::new();
    FOUND.get_or_init(|| Mutex::new(HashMap::new()))
}

fn find_rollout(root: &Path, id: &str) -> Option<PathBuf> {
    let key = (root.to_path_buf(), id.to_string());
    let known = {
        let found = found_rollouts().lock().unwrap_or_else(|e| e.into_inner());
        found.get(&key).cloned()
    };
    if let Some(path) = known.filter(|path| path.symlink_metadata().is_ok_and(|log| log.is_file()))
    {
        return Some(path);
    }
    let path = list_files(root, 3, |name| rollout_id(name).as_deref() == Some(id))
        .into_iter()
        .map(|(path, _, _)| path)
        .next()?;
    let mut found = found_rollouts().lock().unwrap_or_else(|e| e.into_inner());
    found.insert(key, path.clone());
    Some(path)
}
