//! The written plan of a session: which of the files it touched is the plan, and reading it.

use dawsha_agents::inventory::FileTouch;
use dawsha_core::local_path::{is_local, stays_local};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const READ_MAX: u64 = 1024 * 1024;
const TITLE_MAX: usize = 120;

/// A plan the Plan tab links to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDoc {
    pub path: String,
    pub title: String,
}

fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

/// A Markdown file inside a folder named `plans`.
fn is_plan(path: &str) -> bool {
    let mut parts = path.rsplit(['/', '\\']);
    let _name = parts.next();
    is_markdown(path) && parts.any(|part| part.eq_ignore_ascii_case("plans"))
}

/// The newest plan the session created or edited; without one, the newest it read.
pub fn pick(files: &[FileTouch]) -> Option<&FileTouch> {
    files
        .iter()
        .filter(|file| is_plan(&file.path))
        .max_by_key(|file| (file.edits > 0 || file.created, file.last_at_ms))
}

/// The plan of a session started in `folder`, with its first heading or else its file name.
pub fn describe(files: &[FileTouch], folder: &str) -> Option<PlanDoc> {
    let named = &pick(files)?.path;
    let path = if Path::new(named).has_root() || named.get(1..2) == Some(":") {
        PathBuf::from(named)
    } else {
        Path::new(folder).join(named)
    };
    let path = path.to_string_lossy().into_owned();
    let title = read(&path)
        .ok()
        .and_then(|text| heading(&text))
        .unwrap_or_else(|| {
            path.rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_string()
        });
    Some(PlanDoc { path, title })
}

fn heading(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(|words| words.trim().chars().take(TITLE_MAX).collect::<String>())
        .filter(|words| !words.is_empty())
}

/// The text of a plan file. Network and device paths are refused before the disk is touched.
pub fn read(path: &str) -> Result<String, String> {
    let file = Path::new(path);
    if !is_markdown(path) {
        return Err("Only Markdown plans are opened.".to_string());
    }
    if !is_local(file) || !stays_local(file) {
        return Err("Only files on this computer can be opened.".to_string());
    }
    let meta =
        std::fs::metadata(file).map_err(|_| "That plan file no longer exists.".to_string())?;
    if !meta.is_file() || meta.len() > READ_MAX {
        return Err("That plan is too large to open here.".to_string());
    }
    let mut bytes = Vec::new();
    File::open(file)
        .and_then(|open| open.take(READ_MAX).read_to_end(&mut bytes))
        .map_err(|error| format!("The plan could not be read: {error}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// `path` from `root` on, when it lies inside it.
pub fn inside(root: &str, path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let root = root.replace('\\', "/");
    let root = root.trim_end_matches('/');
    path.get(..root.len())
        .filter(|head| !root.is_empty() && head.eq_ignore_ascii_case(root))
        .and_then(|_| path[root.len()..].strip_prefix('/'))
        .filter(|rest| !rest.split('/').any(|part| part == ".."))
        .map(str::to_string)
}
