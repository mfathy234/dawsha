//! Reads an agent's session log for the Chat view: its turns (the part the chat shows), how many handover texts it holds, and
//! the to-do list the agent last wrote. It runs on a background task, so the window never waits for the log.

use crate::chat::{handovers_in, part_of};
use crate::chat_compose::Limit;
use crate::chat_log_cache::{Ending, Kept};
use dawsha_chat::todo::Progress;
use dawsha_chat::{NoticeKind, Turn};
use dawsha_core::local_path::is_local;
use dawsha_sessions::timeline::log_locator;
use dawsha_sessions::SessionHomes;
use dawsha_timeline::log_tail::{LogAgent, LogRequest};
use serde_json::Value;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The sentence shown when the agents' folders cannot be found.
const NO_HOME: &str = "Could not find your home folder.";
/// How much of the end of a log is searched for the latest to-do list.
const TODO_TAIL_BYTES: u64 = 2 * 1024 * 1024;

/// What one read of a log gives the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRead {
    /// The turns of the requested part of the log.
    pub turns: Vec<Turn>,
    /// How many handover texts the whole log holds.
    pub handovers: usize,
    /// The to-do list the agent last wrote, if any.
    pub todo: Option<Progress>,
    /// The latest agent plan, with each step's saved label and status.
    pub plan: Vec<PlanLine>,
    /// A question the log still waits on.
    pub ask: Option<crate::chat_compose::LoggedAsk>,
    /// The background work the session started.
    pub background: Vec<crate::chat_compose::Work>,
    /// Image handles prepared on the log worker and reused when bytes match.
    pub images: Vec<crate::chat::PreparedChatImage>,
    /// First global image index included in the prepared window.
    pub image_start: usize,
}

/// One line from the latest to-do plan in an agent log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanLine {
    /// The step label shown in Mini.
    pub label: String,
    /// The saved status, such as `completed`, `in_progress` or `pending`.
    pub status: String,
    /// Present-tense wording supplied while the step is running.
    pub active: Option<String>,
}

impl From<dawsha_agents::inventory::InventoryStep> for PlanLine {
    fn from(step: dawsha_agents::inventory::InventoryStep) -> Self {
        Self {
            label: step.label,
            status: step.status,
            active: step.active,
        }
    }
}

/// Checks a transcript image against its canonical project or paste root before reading bounded bytes.
pub fn read_transcript_image(path: &Path, project_folder: &Path) -> Result<Vec<u8>, String> {
    read_transcript_image_with(
        path,
        project_folder,
        |path| std::fs::canonicalize(path),
        read_checked_image,
    )
}

/// Checks a transcript image path before calling any filesystem reader.
pub fn read_transcript_image_with(
    path: &Path,
    project_folder: &Path,
    mut canonicalize: impl FnMut(&Path) -> io::Result<PathBuf>,
    mut read: impl FnMut(&Path) -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    if !is_local(path) || !is_local(project_folder) {
        return Err("Network or device image paths are not allowed in Chat.".into());
    }
    let project = canonicalize(project_folder)
        .map_err(|error| format!("Could not check the project folder for this image: {error}"))?;
    let paste = std::env::var_os("DAWSHA_PASTE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("dawsha-paste"));
    let mut roots = vec![project];
    match canonicalize(&paste) {
        Ok(root) => roots.push(root),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Could not check the paste folder for this image: {error}"
            ))
        }
    }
    let resolved = canonicalize(path)
        .map_err(|error| format!("Could not open the transcript image: {error}"))?;
    if !is_local(&resolved) || !roots.iter().all(|root| is_local(root)) {
        return Err("Network or device image paths are not allowed in Chat.".into());
    }
    if !roots.iter().any(|root| resolved.starts_with(root)) {
        return Err("The transcript image is outside its allowed folder.".into());
    }
    read(&resolved)
}

fn read_checked_image(resolved: &Path) -> Result<Vec<u8>, String> {
    let metadata = std::fs::metadata(resolved)
        .map_err(|error| format!("Could not check the transcript image size: {error}"))?;
    if metadata.len() > dawsha_chat::images::MAX_IMAGE_BYTES {
        return Err("The transcript image is too large.".into());
    }
    let mut file = File::open(resolved)
        .map_err(|error| format!("Could not read the transcript image: {error}"))?;
    let bound = dawsha_chat::images::MAX_IMAGE_BYTES.saturating_add(1);
    let mut bytes = Vec::new();
    file.by_ref()
        .take(bound)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the transcript image: {error}"))?;
    let count = u64::try_from(bytes.len())
        .map_err(|_| "The transcript image size could not be checked.".to_string())?;
    if count > dawsha_chat::images::MAX_IMAGE_BYTES {
        return Err("The transcript image is too large.".into());
    }
    if dawsha_chat::images::image_type(&bytes).is_none() {
        return Err("The transcript file is not a supported image.".into());
    }
    Ok(bytes)
}

/// Reads the part of the log `part` names (see [`part_of`]). Without a request, or when the log is not there yet, the chat is empty.
pub fn read_log(
    homes: Option<&SessionHomes>,
    request: Option<LogRequest>,
    part: Option<usize>,
) -> Result<LogRead, String> {
    read_log_with_cache(
        homes,
        request,
        part,
        &std::collections::HashMap::new(),
        None,
    )
}

/// Reads a log and prepares the bounded image cache on the background worker.
pub fn read_log_with_cache(
    homes: Option<&SessionHomes>,
    request: Option<LogRequest>,
    part: Option<usize>,
    cached: &crate::chat::CachedChatImages,
    image_start: Option<usize>,
) -> Result<LogRead, String> {
    let empty = LogRead {
        turns: Vec::new(),
        handovers: 0,
        todo: None,
        plan: Vec::new(),
        ask: None,
        background: Vec::new(),
        images: Vec::new(),
        image_start: 0,
    };
    let Some(request) = request else {
        return Ok(empty);
    };
    let homes = homes.ok_or_else(|| NO_HOME.to_string())?;
    let mut locate = log_locator(homes.clone());
    let Some(path) = locate(&request).filter(|path| is_local(path)) else {
        return Ok(empty);
    };
    let folder = request.folder.as_str();
    let (mut turns, handovers, ending) =
        crate::chat_log_cache::read(agent_name(request.agent), folder, &path, |kept, changed| {
            read_pictures(kept, Path::new(folder));
            let ending = ending_of(kept, changed, &path);
            let whole = kept.follower.turns();
            (part_of(whole, part), handovers_in(whole), ending)
        })
        .map_err(|error| format!("The chat log could not be read: {error}"))?;
    dawsha_chat::bounds::shorten(&mut turns);
    let count = turns
        .iter()
        .map(|turn| turn.image_data.len())
        .sum::<usize>();
    let image_start =
        image_start.unwrap_or_else(|| count.saturating_sub(crate::chat::CHAT_IMAGE_CACHE_MAX));
    let images = crate::chat::prepare_chat_image_window(&turns, cached, image_start);
    crate::chat::retain_prepared_chat_images(&mut turns, &images);
    Ok(LogRead {
        turns,
        handovers,
        todo: progress_of(&ending.plan),
        plan: ending.plan,
        ask: ending.ask,
        background: ending.background,
        images,
        image_start,
    })
}

/// Reads the pictures the new turns name, once each.
fn read_pictures(kept: &mut Kept, folder: &Path) {
    let mut added = false;
    for turn in kept.follower.turns_mut() {
        for path in std::mem::take(&mut turn.image_paths) {
            match read_transcript_image(&path, folder) {
                Ok(bytes) => turn.image_data.push(bytes.into()),
                Err(error) => turn.image_errors.push(error),
            }
            added = true;
        }
    }
    if added {
        kept.follower.bound_pictures();
    }
}

/// The plan, the waiting question and the background work, read again only when the log changed.
fn ending_of(kept: &mut Kept, changed: bool, path: &Path) -> Ending {
    if let Some(ending) = kept.ending.as_ref().filter(|_| !changed) {
        return ending.clone();
    }
    let tail = read_tail(path).unwrap_or_default();
    let ending = Ending {
        plan: latest_plan(&tail).unwrap_or_default(),
        ask: crate::chat_compose::pending_ask(&tail),
        background: crate::chat_compose::background_work(&tail),
    };
    kept.ending = Some(ending.clone());
    ending
}

/// The usage limit the log ends with, until its reset time has passed or something was said after it.
pub fn limit_in(turns: &[Turn], now_ms: i64) -> Option<Limit> {
    let resets_at = turns
        .iter()
        .rev()
        .take_while(|turn| turn.role == "notice")
        .find_map(|turn| match turn.notice {
            Some(NoticeKind::Limit { resets_at }) => Some(resets_at),
            _ => None,
        })?;
    resets_at
        .is_none_or(|at| at > now_ms)
        .then_some(Limit { resets_at })
}

/// The name the transcript reader uses for an agent.
pub fn agent_name(agent: LogAgent) -> &'static str {
    match agent {
        LogAgent::Claude => "claude",
        LogAgent::Codex => "codex",
        LogAgent::Agy => "agy",
    }
}

pub(crate) fn read_tail(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TODO_TAIL_BYTES)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The latest to-do list in the end of a log.
pub(crate) fn todo_in(text: &str) -> (Option<Progress>, Vec<PlanLine>) {
    let plan = latest_plan(text).unwrap_or_default();
    (progress_of(&plan), plan)
}

/// How far back a log is searched for the session's pull request, the first time it is read.
const PULL_TAIL_BYTES: u64 = 64 * 1024 * 1024;

/// The pull request of a log read for the first time: it may have been opened long before the end.
pub fn opened_pull_far(agent: LogAgent, path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(PULL_TAIL_BYTES)))
        .ok()?;
    let mut lines = io::BufReader::new(file);
    let (mut kept, mut line) = (String::new(), Vec::new());
    while io::BufRead::read_until(&mut lines, b'\n', &mut line).ok()? > 0 {
        let text = String::from_utf8_lossy(&line);
        if about_pull(&text) {
            kept.push_str(text.trim_end());
            kept.push('\n');
        }
        line.clear();
    }
    opened_pull(agent, &kept)
}

fn about_pull(line: &str) -> bool {
    line.contains("pull") || line.contains("gh pr ") || line.contains("pr create")
}

/// The pull request the session last opened, read from the end of its log, until it merges or closes one itself.
pub fn opened_pull(agent: LogAgent, text: &str) -> Option<String> {
    use dawsha_agents::inventory::{InventoryAgent, InventoryParser};
    let creates = |line: &&str| line.contains("pr create") || line.contains("create_pull");
    text.lines().find(creates)?;
    let mut parser = InventoryParser::new(match agent {
        LogAgent::Claude => InventoryAgent::Claude,
        LogAgent::Codex => InventoryAgent::Codex,
        LogAgent::Agy => InventoryAgent::Agy,
    });
    for line in text.lines().filter(|line| about_pull(line)) {
        parser.feed(line);
        parser.feed("\n");
    }
    parser
        .snapshot()
        .pulls
        .into_iter()
        .find(|pull| pull.state != "seen")
        .filter(|pull| pull.state == "opened")
        .map(|pull| pull.url)
}

/// The newest TodoWrite call in a Claude log: how many steps are done, and the step under way (or the next one).
pub fn latest_todo(text: &str) -> Option<Progress> {
    progress_of(&latest_plan(text)?)
}

fn latest_plan(text: &str) -> Option<Vec<PlanLine>> {
    text.lines()
        .rev()
        .filter(|line| {
            ["TodoWrite", "update_steps", "update_plan"]
                .iter()
                .any(|name| line.contains(name))
        })
        .find_map(todos_of_line)
}

pub(crate) fn progress_of(steps: &[PlanLine]) -> Option<Progress> {
    if steps.is_empty() {
        return None;
    }
    let done = steps
        .iter()
        .filter(|step| step.status == "completed")
        .count();
    let current = steps
        .iter()
        .find(|step| step.status == "in_progress")
        .or_else(|| steps.iter().find(|step| step.status != "completed"))
        .map(|step| step.active.as_ref().unwrap_or(&step.label).clone())
        .unwrap_or_default();
    Some(Progress {
        done,
        total: steps.len(),
        current,
    })
}

fn todos_of_line(line: &str) -> Option<Vec<PlanLine>> {
    let record: Value = serde_json::from_str(line).ok()?;
    if let Some(steps) = dawsha_agents::inventory::codex_plan(&record) {
        return Some(steps.into_iter().map(PlanLine::from).collect());
    }
    let todos = match record.pointer("/message/content").and_then(Value::as_array) {
        Some(content) => content
            .iter()
            .filter(|part| {
                part.get("type").and_then(Value::as_str) == Some("tool_use")
                    && part.get("name").and_then(Value::as_str) == Some("TodoWrite")
            })
            .find_map(|part| part.pointer("/input/todos")?.as_array())?
            .clone(),
        None => dawsha_timeline::agy::calls(&record)
            .iter()
            .rev()
            .find(|call| call.name == "update_steps")?
            .todos(),
    };
    Some(
        todos
            .iter()
            .map(|todo| {
                let status = todo
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("pending");
                let label = todo
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                PlanLine {
                    status: status.to_string(),
                    active: todo
                        .get("activeForm")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    label,
                }
            })
            .collect(),
    )
}
