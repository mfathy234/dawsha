//! The saved projects and how the sidebar is left: order, sort, folded projects and the rail. The
//! settings keys are the ones Dawsha 1 uses.

use serde_json::{json, Map, Value};

/// Dawsha 1's key for "show initials even when there is a picture".
pub const INITIALS_KEY: &str = "noIcon";
/// The letters the owner typed for the tile.
pub const LETTERS_KEY: &str = "iconLetters";
/// The name of the symbol the owner picked for the tile.
pub const SYMBOL_KEY: &str = "iconSymbol";

/// A folder sessions start in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Stays the same when the folder is located somewhere else.
    pub id: String,
    /// The name shown.
    pub name: String,
    /// The folder.
    pub folder: String,
    /// Pinned projects stay first.
    pub pinned: bool,
    /// The colour the owner picked, as `#rrggbb`.
    pub color: Option<String>,
    /// The other saved keys of the project, kept as read; `noIcon` is one of them.
    pub extra: Map<String, Value>,
}

impl Project {
    /// Whether the owner chose initials over any picture.
    pub fn initials(&self) -> bool {
        self.extra.get(INITIALS_KEY) == Some(&Value::Bool(true))
    }

    /// The saved text under `key` of `extra`.
    pub fn saved_text(&self, key: &str) -> Option<&str> {
        self.extra
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    }

    /// A project for `folder`, named after it.
    pub fn new(folder: &str) -> Self {
        let folder = crate::recent::clean(folder).unwrap_or_else(|| folder.to_string());
        let name = crate::recent::label(&folder);
        Self {
            id: folder.to_lowercase(),
            name: if name.is_empty() {
                "Home folder".into()
            } else {
                name
            },
            folder,
            pinned: false,
            color: None,
            extra: Map::new(),
        }
    }
}

/// The order of the projects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// The busiest lately first.
    #[default]
    Recent,
    /// A to Z.
    Name,
    /// The stored order.
    Manual,
}

impl Sort {
    /// Every sort, as the menu lists them.
    pub const ALL: [(Sort, &'static str); 3] = [
        (Sort::Recent, "Recent activity"),
        (Sort::Name, "Name"),
        (Sort::Manual, "Manual"),
    ];

    fn id(self) -> &'static str {
        match self {
            Sort::Recent => "recent",
            Sort::Name => "name",
            Sort::Manual => "manual",
        }
    }
}

/// What the sidebar keeps between starts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SidebarPrefs {
    /// The projects, in the stored order.
    pub projects: Vec<Project>,
    /// The order they are listed in.
    pub sort: Sort,
    /// Whether projects without sessions are left out.
    pub hide_empty: bool,
    /// The ids of the projects whose sessions are folded away.
    pub folded: Vec<String>,
    /// The ids of projects whose Finished groups are open.
    pub finished_open: Vec<String>,
    /// Whether the sidebar is folded to the rail.
    pub collapsed: bool,
}

impl SidebarPrefs {
    /// Whether a project's Finished group is open, including while finding text.
    pub fn finished_is_open(&self, id: &str, filtering: bool) -> bool {
        filtering || self.finished_open.iter().any(|open| open == id)
    }

    /// Reads the sidebar's keys. A file written before projects were kept lists its folders as
    /// projects.
    pub fn parse(
        obj: &Map<String, Value>,
        recent: &[String],
        folder: Option<&str>,
        warnings: &mut Vec<String>,
    ) -> Self {
        let mut prefs = SidebarPrefs::default();
        match obj.get("projects") {
            Some(Value::Array(items)) => {
                for item in items {
                    match parse_project(item) {
                        Some(project) => prefs.push(project),
                        None => warnings.push("A project without a folder was ignored".into()),
                    }
                }
            }
            other => {
                if other.is_some() {
                    warnings.push("projects must be a list".into());
                }
                for path in folder.into_iter().chain(recent.iter().map(String::as_str)) {
                    prefs.add_folder(path);
                }
            }
        }
        prefs.sort = match obj.get("sidebarSort").and_then(Value::as_str) {
            Some("name") => Sort::Name,
            Some("manual") => Sort::Manual,
            _ => Sort::Recent,
        };
        let flag = |key: &str| obj.get(key).and_then(Value::as_bool) == Some(true);
        prefs.hide_empty = flag("sidebarHideEmpty");
        prefs.collapsed = flag("sidebarCollapsed");
        if let Some(items) = obj.get("foldedProjects").and_then(Value::as_array) {
            prefs.folded = items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(items) = obj.get("finishedOpenProjects").and_then(Value::as_array) {
            prefs.finished_open = items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        prefs
    }

    /// Adds the sidebar's keys to the settings object.
    pub fn write(&self, obj: &mut Map<String, Value>) {
        let projects: Vec<Value> = self
            .projects
            .iter()
            .map(|p| {
                let mut saved = p.extra.clone();
                saved.insert("id".into(), json!(p.id));
                saved.insert("name".into(), json!(p.name));
                saved.insert("folder".into(), json!(p.folder));
                saved.insert("pinned".into(), json!(p.pinned));
                saved.insert("color".into(), json!(p.color));
                Value::Object(saved)
            })
            .collect();
        obj.insert("projects".into(), Value::Array(projects));
        obj.insert("sidebarSort".into(), json!(self.sort.id()));
        obj.insert("sidebarHideEmpty".into(), json!(self.hide_empty));
        obj.insert("foldedProjects".into(), json!(self.folded));
        obj.insert("finishedOpenProjects".into(), json!(self.finished_open));
        obj.insert("sidebarCollapsed".into(), json!(self.collapsed));
    }

    fn push(&mut self, project: Project) {
        let known = self
            .projects
            .iter()
            .any(|p| p.id == project.id || crate::recent::same(&p.folder, &project.folder));
        if !known {
            self.projects.push(project);
        }
    }

    /// Adds a project for `folder` unless one already has it.
    pub fn add_folder(&mut self, folder: &str) {
        if crate::recent::clean(folder).is_some() {
            self.push(Project::new(folder));
        }
    }

    /// Folds a project's sessions away, or shows them again.
    pub fn toggle_fold(&mut self, id: &str) {
        match self.folded.iter().position(|f| f == id) {
            Some(at) => {
                self.folded.remove(at);
            }
            None => self.folded.push(id.to_string()),
        }
    }

    /// Drops a project and what was kept about it.
    pub fn remove(&mut self, id: &str) {
        self.projects.retain(|p| p.id != id);
        self.folded.retain(|f| f != id);
        self.finished_open.retain(|f| f != id);
    }

    /// A drag in any sort: the manual order starts from what is shown, then the project takes
    /// the target's place among those pinned like it.
    pub fn reorder_from_display(&mut self, displayed: &[String], id: &str, target: &str) {
        let mut ordered: Vec<Project> = displayed
            .iter()
            .filter_map(|shown| self.projects.iter().find(|p| &p.id == shown))
            .cloned()
            .collect();
        ordered.extend(
            self.projects
                .iter()
                .filter(|p| !displayed.contains(&p.id))
                .cloned(),
        );
        ordered.sort_by_key(|p| !p.pinned);
        let at = |id: &str| ordered.iter().position(|p| p.id == id);
        let (Some(from), Some(to)) = (at(id), at(target)) else {
            return;
        };
        if from == to || ordered[from].pinned != ordered[to].pinned {
            return;
        }
        let moved = ordered.remove(from);
        ordered.insert(to, moved);
        self.projects = ordered;
        self.sort = Sort::Manual;
    }

    /// Starts the manual order from the listed one, then swaps `id` with its neighbour in the same
    /// pinned or unpinned group. `up` moves towards the start.
    pub fn move_from_display(&mut self, displayed: &[String], id: &str, up: bool) {
        let mut ordered: Vec<Project> = displayed
            .iter()
            .filter_map(|shown| self.projects.iter().find(|p| &p.id == shown))
            .cloned()
            .collect();
        ordered.extend(
            self.projects
                .iter()
                .filter(|p| !displayed.contains(&p.id))
                .cloned(),
        );
        ordered.sort_by_key(|p| !p.pinned);
        let Some(at) = ordered.iter().position(|p| p.id == id) else {
            return;
        };
        let other = if up { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(other) =
            other.filter(|&o| o < ordered.len() && ordered[o].pinned == ordered[at].pinned)
        {
            ordered.swap(at, other);
            self.projects = ordered;
            self.sort = Sort::Manual;
        }
    }
}

fn parse_project(value: &Value) -> Option<Project> {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
    };
    let mut project = Project::new(text("folder")?);
    if let Some(id) = text("id") {
        project.id = id.to_string();
    }
    if let Some(name) = text("name") {
        project.name = name.to_string();
    }
    project.pinned = value.get("pinned").and_then(Value::as_bool) == Some(true);
    project.color = text("color").map(str::to_string);
    if let Some(saved) = value.as_object() {
        project.extra = saved.clone();
        for key in ["id", "name", "folder", "pinned", "color"] {
            project.extra.remove(key);
        }
    }
    Some(project)
}
