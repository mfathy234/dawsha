//! Which files a task may change, judged from text alone.

use dawsha_missions::{allowed_path, overlaps, MissionTask};

/// A path as the plan keeps it: forward slashes, no `./` and no slash at the end. None when a task may not own it.
pub fn clean(path: &str) -> Option<String> {
    let path = path.trim().replace('\\', "/");
    let path = path
        .strip_prefix("./")
        .unwrap_or(&path)
        .trim_end_matches('/');
    allowed_path(path).then(|| path.to_string())
}

/// The shape the missions overlap rule reads; only the paths count.
fn scope(paths: &[String]) -> MissionTask {
    MissionTask {
        id: String::new(),
        title: String::new(),
        milestone: String::new(),
        repo: ".".into(),
        paths: paths.to_vec(),
        needs: Vec::new(),
        tests: Vec::new(),
        minutes: 0,
        quota: 0,
        verify_command: None,
    }
}

/// Whether two lists name a file or folder of each other.
pub fn overlap(a: &[String], b: &[String]) -> bool {
    overlaps(&scope(a), &scope(b))
}

/// Whether a file is one of the listed ones or inside a listed folder. Windows ignores the case of names.
pub fn covers(may_change: &[String], file: &str) -> bool {
    let file = file.replace('\\', "/").to_lowercase();
    may_change.iter().any(|held| {
        let held = held.to_lowercase();
        file == held
            || file
                .strip_prefix(&held)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The changed files a task was not allowed to touch.
pub fn outside(may_change: &[String], changed: &[String]) -> Vec<String> {
    changed
        .iter()
        .filter(|file| !covers(may_change, file))
        .cloned()
        .collect()
}
