//! Automatic layout snapshots: the open panes, saved every fifteen minutes in `layout-snapshots.json` so a layout can be restored later.
use crate::atomic::write_atomic;
use crate::clock::now_millis;
use serde_json::{json, Value};
use std::io;
use std::path::PathBuf;

/// Minimum time between two automatic snapshots.
pub const LAYOUT_SNAPSHOT_INTERVAL_MS: i64 = 15 * 60_000;
/// Newest snapshots kept.
pub const LAYOUT_SNAPSHOT_LIMIT: usize = 48;
const MAX_NAMES: usize = 4;
const NO_PANES: &[Value] = &[];

/// One saved layout. The workspace is kept as the window wrote it.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSnapshot {
    /// When the snapshot was taken, in epoch milliseconds.
    pub at: i64,
    /// The workspace object, with its `panes` list.
    pub workspace: Value,
}

/// Reads and writes the snapshot file at a fixed path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutSnapshotStore {
    file: PathBuf,
    last_at: Option<i64>,
}

impl LayoutSnapshotStore {
    /// A store that keeps its snapshots in `file`.
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            last_at: None,
        }
    }

    /// The saved snapshots, newest first. A missing file gives none. A damaged file is renamed to `<name>.corrupt-<time>` and gives none.
    pub fn list(&self) -> io::Result<Vec<LayoutSnapshot>> {
        Ok(self.read()?.0)
    }

    /// Like [`Self::list`], and also says where a damaged file was kept, so the person can be told.
    pub fn read(&self) -> io::Result<(Vec<LayoutSnapshot>, Option<PathBuf>)> {
        let bytes = match std::fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), None)),
            Err(error) => return Err(error),
        };
        let parsed = serde_json::from_slice::<Value>(&bytes).ok();
        let Some(entries) = parsed
            .as_ref()
            .and_then(Value::as_array)
            .filter(|list| list.iter().all(valid_snapshot))
        else {
            return Ok((Vec::new(), Some(self.backup()?)));
        };
        let mut snapshots: Vec<LayoutSnapshot> =
            entries.iter().filter_map(snapshot_from_json).collect();
        snapshots.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.at));
        snapshots.truncate(LAYOUT_SNAPSHOT_LIMIT);
        Ok((snapshots, None))
    }

    /// Saves `workspace` as a snapshot taken at `now`, when snapshots are on, the layout has panes, and the newest saved snapshot is at least fifteen minutes old. Returns where a damaged file was kept, when one was found.
    pub fn capture(
        &mut self,
        enabled: bool,
        workspace: &Value,
        now: i64,
    ) -> io::Result<Option<PathBuf>> {
        if !enabled || panes(workspace).is_empty() {
            return Ok(None);
        }
        if self
            .last_at
            .is_some_and(|last| now - last < LAYOUT_SNAPSHOT_INTERVAL_MS)
        {
            return Ok(None);
        }
        let (snapshots, set_aside) = self.read()?;
        let newest = snapshots.first().map(|snapshot| snapshot.at);
        self.last_at = newest;
        if newest.is_some_and(|at| now - at < LAYOUT_SNAPSHOT_INTERVAL_MS) {
            return Ok(set_aside);
        }
        let mut updated = vec![LayoutSnapshot {
            at: now,
            workspace: workspace.clone(),
        }];
        updated.extend(snapshots);
        updated.truncate(LAYOUT_SNAPSHOT_LIMIT);
        self.write(&updated)?;
        self.last_at = Some(now);
        Ok(set_aside)
    }

    fn write(&self, snapshots: &[LayoutSnapshot]) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let body = Value::Array(
            snapshots
                .iter()
                .map(|snapshot| json!({"at": snapshot.at, "workspace": snapshot.workspace}))
                .collect(),
        );
        write_atomic(&self.file, body.to_string().as_bytes())
    }

    fn backup(&self) -> io::Result<PathBuf> {
        let mut name = self.file.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".corrupt-{}", now_millis()));
        let kept = self.file.with_file_name(name);
        std::fs::rename(&self.file, &kept)?;
        Ok(kept)
    }
}

/// A short line for the restore list: the pane count, then the first four pane names.
pub fn describe_snapshot(snapshot: &LayoutSnapshot) -> String {
    let panes = panes(&snapshot.workspace);
    let names: Vec<String> = panes.iter().map(pane_name).collect();
    let shown: Vec<&str> = names.iter().take(MAX_NAMES).map(String::as_str).collect();
    let plural = if panes.len() == 1 { "" } else { "s" };
    let more = if names.len() > MAX_NAMES { ", …" } else { "" };
    format!("{} pane{plural}: {}{more}", panes.len(), shown.join(", "))
}

fn valid_snapshot(value: &Value) -> bool {
    value
        .get("at")
        .and_then(Value::as_i64)
        .is_some_and(|at| at >= 0)
        && value
            .get("workspace")
            .and_then(|workspace| workspace.get("panes"))
            .is_some_and(Value::is_array)
}

fn snapshot_from_json(value: &Value) -> Option<LayoutSnapshot> {
    let at = value.get("at")?.as_i64()?;
    let workspace = value.get("workspace")?.clone();
    Some(LayoutSnapshot { at, workspace })
}

fn panes(workspace: &Value) -> &[Value] {
    workspace
        .get("panes")
        .and_then(Value::as_array)
        .map_or(NO_PANES, Vec::as_slice)
}

fn pane_name(pane: &Value) -> String {
    let tabs = pane
        .get("tabs")
        .and_then(Value::as_array)
        .map_or(NO_PANES, Vec::as_slice);
    let active = pane
        .get("activeIndex")
        .and_then(Value::as_u64)
        .and_then(|index| usize::try_from(index).ok())
        .unwrap_or(0);
    let tab = tabs.get(active).or_else(|| tabs.first());
    let name = tab
        .and_then(|tab| tab.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let label = tab
        .and_then(|tab| tab.get("label"))
        .and_then(Value::as_str)
        .filter(|label| !label.is_empty());
    name.or(label).unwrap_or("Session").to_string()
}
