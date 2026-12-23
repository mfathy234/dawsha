//! Which saved project a recording's folder belongs to, read from the window's settings file.

use serde_json::Value;
use std::path::Path;

const SETTINGS_MAX: u64 = 4 * 1024 * 1024;

/// The id and name of the project whose folder holds `cwd`; the deepest one wins.
pub fn holding(settings: &Path, cwd: &str) -> Option<(String, String)> {
    let size = std::fs::metadata(settings).ok()?.len();
    let text = (size <= SETTINGS_MAX)
        .then(|| std::fs::read_to_string(settings).ok())
        .flatten()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let key = |folder: &str| {
        let folder = folder.replace('/', "\\").to_lowercase();
        format!("{}\\", folder.trim_end_matches('\\'))
    };
    let here = key(cwd);
    value
        .get("projects")?
        .as_array()?
        .iter()
        .filter_map(|project| {
            let part = |name: &str| project.get(name).and_then(Value::as_str);
            let folder = key(part("folder")?);
            (folder.len() > 1 && here.starts_with(&folder)).then_some((
                folder.len(),
                part("id")?.to_string(),
                part("name")?.to_string(),
            ))
        })
        .max_by_key(|found| found.0)
        .map(|(_, id, name)| (id, name))
}
