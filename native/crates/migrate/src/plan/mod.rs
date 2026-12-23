//! Works out, from the staged copies and the native files as they are now, what would be written.

mod lists;
pub(crate) mod missions;
mod settings;

use crate::files::{self, entries, DATABASE_MAX, HISTORY_FILE_MAX, JSON_MAX};
use crate::{Kind, Staged};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub use settings::{Merged, SettingsCodec};

/// The files one store lives in, relative to the profile, with the largest size read.
pub(crate) fn source_files(source: &Path, kind: Kind) -> Vec<(String, u64)> {
    let one = |rel: &str| vec![(rel.to_string(), JSON_MAX)];
    match kind {
        Kind::Snapshots => one("layout-snapshots.json"),
        Kind::Notifications => one("notification-history.json"),
        Kind::ShellHistory => one("shell-history.json"),
        Kind::Connections => one("db-connections.json"),
        Kind::Breakpoints => vec![
            ("debug-breakpoints.json".into(), JSON_MAX),
            ("debug-selected.json".into(), JSON_MAX),
        ],
        Kind::Missions => missions::FILES
            .iter()
            .map(|name| (format!("missions/{name}"), DATABASE_MAX))
            .collect(),
        Kind::FileVersions => {
            let root = source.join("local-history");
            let mut found = Vec::new();
            for (folder, _) in entries(&root).into_iter().filter(|(_, dir)| *dir) {
                for (file, dir) in entries(&root.join(&folder)) {
                    if !dir && file.ends_with(".json") {
                        found.push((format!("local-history/{folder}/{file}"), HISTORY_FILE_MAX));
                    }
                }
            }
            found
        }
        _ => Vec::new(),
    }
}

/// One native file to be replaced.
pub(crate) struct Out {
    pub rel: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct Planned {
    pub files: Vec<Out>,
    pub missions: Vec<missions::Row>,
    /// What each store brings, one line each.
    pub lines: Vec<String>,
    /// Clashes, skipped stores and things to do by hand.
    pub notes: Vec<String>,
}

/// Released project ids mapped to the ids and folders used here.
#[derive(Default)]
pub(crate) struct Projects {
    pub ids: BTreeMap<String, String>,
    pub folders: BTreeMap<String, String>,
}

fn folder_key(folder: &str) -> String {
    folder
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn map_projects(released: Option<&Map<String, Value>>, native: Option<&Value>) -> Projects {
    let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
    let text = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let here = list(native);
    let mut out = Projects::default();
    for project in list(released.and_then(|r| r.get("projects"))) {
        let (id, folder) = (text(&project, "id"), text(&project, "folder"));
        let found = here
            .iter()
            .find(|p| folder_key(&text(p, "folder")) == folder_key(&folder));
        if let Some(found) = found {
            out.ids.insert(id.clone(), text(found, "id"));
        }
        out.folders.insert(id, folder);
    }
    out
}

pub(crate) fn build(
    native: &Path,
    staged: &Staged,
    codec: &dyn SettingsCodec,
) -> Result<Planned, String> {
    let source = staged.folder.join("source");
    let mut planned = Planned {
        notes: staged.skipped.clone(),
        ..Planned::default()
    };
    let released = files::read(&source.join("settings.json"), JSON_MAX)?
        .map(|bytes| crate::scan::settings(&bytes))
        .transpose();
    let released = match released {
        Ok(released) => released,
        Err(why) => {
            planned.notes.push(why);
            None
        }
    };
    let mut native_projects = None;
    if staged.kinds.iter().any(|k| k.in_settings()) {
        if let Some(released) = &released {
            match settings::plan(native, released, &staged.kinds, codec, &mut planned) {
                Ok(projects) => native_projects = projects,
                Err(why) => planned.notes.push(why),
            }
        }
    }
    if native_projects.is_none() {
        native_projects = settings::current(native)?.remove("projects");
    }
    let projects = map_projects(released.as_ref(), native_projects.as_ref());
    for kind in staged.kinds.iter().copied().filter(|k| !k.in_settings()) {
        let result = if kind == Kind::Missions {
            missions::plan(native, &source, &projects, &mut planned)
        } else {
            lists::plan(native, &source, kind, &projects, &mut planned)
        };
        if let Err(why) = result {
            planned
                .notes
                .push(format!("{} skipped. {why}", kind.label()));
        }
    }
    Ok(planned)
}
