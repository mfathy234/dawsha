//! The Files view's state: the project it shows, the explorer's folders and selection, the open tabs, the search form and
//! its results, and the explorer dialogs. Pure, so the changes are tested without a window; the reads and writes that
//! feed them are in `app::files`.

use crate::app::files::editor::EditorDocument;
use crate::files_load::ViewFile;
use crate::files_tree::{tree_rows, TreeRow};
use dawsha_files::{EntryKind, ExplorerListing, ProjectWatch, SearchRequest, SearchResult};
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// The height of one line of the viewer, in pixels; a search hit scrolls by it.
pub const LINE_HEIGHT: f32 = 18.0;

/// The id of the viewer's scrollable, so a search hit can scroll it to its line.
pub fn viewer_id() -> iced::widget::Id {
    iced::widget::Id::new("files-viewer")
}

/// Which panel the left column shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilesMode {
    /// The project's tree.
    #[default]
    Explorer,
    /// Find in files.
    Search,
}

/// What an open tab shows: the file while it loads, the file, or the reason it cannot be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabBody {
    Loading,
    Ready(ViewFile),
    Failed(String),
}

/// One open file: its project-relative path, what it shows, and the line a search opened it at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTab {
    pub path: String,
    pub body: TabBody,
    pub line: Option<usize>,
}

/// An explorer dialog: a new file or folder, a rename, a move, or a delete. Each names what it acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    New {
        kind: EntryKind,
        parent: String,
        name: String,
        error: Option<String>,
    },
    Rename {
        path: String,
        name: String,
        error: Option<String>,
    },
    Move {
        path: String,
        destination: String,
        error: Option<String>,
    },
    Delete {
        path: String,
        kind: EntryKind,
    },
}

/// The find-in-files form: the query, its three switches and the file filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchForm {
    pub query: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub include: String,
}

impl SearchForm {
    /// The request the search runs with.
    pub fn request(&self) -> SearchRequest {
        SearchRequest {
            query: self.query.clone(),
            match_case: self.match_case,
            whole_word: self.whole_word,
            regex: self.regex,
            include: self.include.trim().to_string(),
        }
    }
}

/// Everything the Files view shows and remembers while it is open.
#[derive(Default)]
pub struct FilesState {
    /// The project folder the view shows.
    pub folder: Option<String>,
    /// The project's files, once listed.
    pub listing: Option<ExplorerListing>,
    pub loading: bool,
    /// Why the listing could not be read.
    pub error: Option<String>,
    /// The folders the user expanded.
    pub open_folders: HashSet<String>,
    /// The row the user last clicked.
    pub selected: Option<String>,
    /// Whether git-ignored files are shown in the tree.
    pub show_ignored: bool,
    pub mode: FilesMode,
    pub tabs: Vec<OpenTab>,
    /// The editable document for each loaded text tab.
    pub editors: std::collections::HashMap<String, EditorDocument>,
    /// The index of the tab in front.
    pub active: Option<usize>,
    /// Whether keyboard input belongs to the active editor tab.
    pub editor_focus: bool,
    /// A tab to close after its requested save succeeds.
    pub close_after_save: Option<usize>,
    /// Whether the active editor's find and replace strip is open.
    pub find_open: bool,
    /// Current editor find query.
    pub find_query: String,
    /// Current editor replacement text.
    pub find_replacement: String,
    /// Pointer position in the editor viewport, used for click and drag selection.
    pub editor_pointer: iced::Point,
    /// The offset where an editor mouse drag began.
    pub editor_drag_anchor: Option<usize>,
    /// The latest edit time, for splitting undo groups after a typing pause.
    pub last_editor_input: Option<std::time::Instant>,
    pub search: SearchForm,
    pub results: Option<SearchResult>,
    pub search_error: Option<String>,
    pub searching: bool,
    /// Counts searches, so a result that arrives late is dropped.
    pub search_run: u64,
    pub dialog: Option<Dialog>,
    /// A dirty tab waiting for Save, Don't save, or Cancel before closing.
    pub close_confirmation: Option<usize>,
    /// A line of feedback about the last explorer action.
    pub notice: Option<String>,
    /// The watch of the project folder; dropping it stops the watcher.
    pub watch: Option<ProjectWatch>,
    /// Set by the watcher's thread when the project changed; the window's tick reads and clears it.
    pub changed: Arc<AtomicBool>,
    /// Why the watcher stopped, set by its thread; the window shows it once.
    pub watch_error: Arc<Mutex<Option<String>>>,
    /// True while an explorer write runs; the dialog waits for it.
    pub writing: bool,
}

impl FilesState {
    /// Shows another project folder. Returns false, changing nothing, when it is the one already shown.
    pub fn set_folder(&mut self, folder: Option<String>) -> bool {
        if self.folder == folder {
            return false;
        }
        let show_ignored = self.show_ignored;
        let search = std::mem::take(&mut self.search);
        let run = self.search_run + 1;
        *self = Self {
            folder,
            show_ignored,
            mode: self.mode,
            search,
            search_run: run,
            changed: Arc::clone(&self.changed),
            watch_error: Arc::clone(&self.watch_error),
            ..Self::default()
        };
        true
    }

    /// Expands a folder that is closed, or closes one that is open.
    pub fn toggle_folder(&mut self, path: &str) {
        if !self.open_folders.remove(path) {
            self.open_folders.insert(path.to_string());
        }
    }

    /// Makes a row the selection.
    pub fn select(&mut self, path: &str) {
        self.selected = Some(path.to_string());
        self.editor_focus = false;
    }

    /// Flips whether git-ignored files show. Returns the new setting.
    pub fn toggle_ignored(&mut self) -> bool {
        self.show_ignored = !self.show_ignored;
        self.show_ignored
    }

    /// The explorer's rows for the listing as it is now.
    pub fn tree_rows(&self) -> Vec<TreeRow> {
        match &self.listing {
            Some(listing) => tree_rows(
                &listing.files,
                &listing.ignored,
                self.show_ignored,
                &self.open_folders,
            ),
            None => Vec::new(),
        }
    }

    /// Opens a file in a tab: the existing tab is brought to the front, or a new one is added while it loads.
    /// Returns the tab's index and whether the tab is new (the caller then reads the file).
    pub fn open_tab(&mut self, path: &str, line: Option<usize>) -> (usize, bool) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.path == path) {
            if let Some(tab) = self.tabs.get_mut(index) {
                if line.is_some() {
                    tab.line = line;
                }
            }
            self.active = Some(index);
            self.editor_focus = true;
            return (index, false);
        }
        self.tabs.push(OpenTab {
            path: path.to_string(),
            body: TabBody::Loading,
            line,
        });
        let index = self.tabs.len() - 1;
        self.active = Some(index);
        self.editor_focus = true;
        (index, true)
    }

    /// Stores what a tab shows once its file was read. Does nothing when the tab was closed meanwhile.
    pub fn set_tab_body(&mut self, path: &str, body: TabBody) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path) {
            tab.body = body;
        }
    }

    /// Closes the tab at `index`. The tab in front stays in front; when it was the one closed, the tab
    /// that took its place (or the one before, at the end) comes forward.
    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        self.active = match self.active {
            _ if self.tabs.is_empty() => None,
            Some(active) if active > index => Some(active - 1),
            Some(active) if active == index => Some(index.min(self.tabs.len() - 1)),
            other => other,
        };
    }

    /// The path of the tab in front.
    pub fn active_path(&self) -> Option<&str> {
        self.active
            .and_then(|index| self.tabs.get(index))
            .map(|tab| tab.path.as_str())
    }
}

/// The line above the search results: how many results there are, in how many files, and whether they were cut.
pub fn search_summary(result: &SearchResult) -> String {
    if result.total == 0 {
        return "No results.".to_string();
    }
    let shown: usize = result.files.iter().map(|file| file.matches.len()).sum();
    let files = format!(
        "{} file{}",
        result.files.len(),
        if result.files.len() == 1 { "" } else { "s" }
    );
    if result.truncated {
        return format!(
            "Showing the first {shown} of {} results in {files}. Narrow the search to see the rest.",
            result.total
        );
    }
    format!(
        "{shown} result{} in {files}",
        if shown == 1 { "" } else { "s" }
    )
}

/// Whether `path` is `folder` or sits inside it.
fn is_within(path: &str, folder: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

impl FilesState {
    /// Tabs whose file was moved or renamed follow it to its new path.
    pub fn follow_move(&mut self, from: &str, to: &str) {
        let moved: Vec<(String, String)> = self
            .editors
            .keys()
            .filter(|path| is_within(path, from))
            .map(|path| {
                let rest = path.get(from.len()..).unwrap_or_default();
                (path.clone(), format!("{to}{rest}"))
            })
            .collect();
        for (old, new) in moved {
            if let Some(mut document) = self.editors.remove(&old) {
                document.path = new.clone();
                self.editors.insert(new, document);
            }
        }
        for tab in &mut self.tabs {
            if is_within(&tab.path, from) {
                let rest = tab.path.get(from.len()..).unwrap_or_default();
                tab.path = format!("{to}{rest}");
            }
        }
    }

    /// Closes the tabs of a file, or of every file inside a folder, that was deleted.
    pub fn forget_path(&mut self, path: &str) {
        self.editors.retain(|open, _| !is_within(open, path));
        let mut index = self.tabs.len();
        while index > 0 {
            index -= 1;
            if is_within(&self.tabs[index].path, path) {
                self.close_tab(index);
            }
        }
    }
}

/// One of the find-in-files switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOption {
    MatchCase,
    WholeWord,
    Regex,
}

/// What a finished explorer write changed, so the window can follow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    Created(String),
    Moved { from: String, to: String },
    Deleted(String),
}

/// A message of the Files layout.
#[derive(Debug, Clone)]
pub enum FilesMsg {
    /// The listing of a folder came back; it is dropped when the folder is no longer the one shown.
    Listed(String, Result<ExplorerListing, String>),
    /// Reads the listing again.
    Refresh,
    ToggleFolder(String),
    Select(String),
    /// Opens a file in a tab (from the tree or a search hit, at a line).
    Open(String, Option<usize>),
    ToggleIgnored,
    SetMode(FilesMode),
    ActivateTab(usize),
    CloseTab(usize),
    /// The file of a tab was read.
    Viewed(String, Result<ViewFile, String>),
    /// An editable text file finished loading.
    EditorLoaded(String, Result<EditorDocument, String>),
    /// Saves the active editor tab.
    SaveActive,
    /// Inserts text read from the system clipboard into the active tab.
    EditorPaste(String),
    /// Updates the active editor's find query.
    FindQuery(String),
    /// Updates the active editor's replacement text.
    FindReplacement(String),
    /// Moves to the next matching editor range.
    FindNext,
    /// Replaces the current editor match.
    FindReplace,
    /// Replaces every editor match.
    FindReplaceAll,
    /// Closes the editor find strip.
    FindClose,
    /// Moves the pointer within the editor viewport.
    EditorPointerMoved(iced::Point),
    /// Starts an editor click or drag selection.
    EditorPointerPressed,
    /// Ends an editor drag selection.
    EditorPointerReleased,
    /// The requested editor save finished.
    EditorSaved(String, Result<String, String>),
    /// Chooses an action in the unsaved tab close confirmation.
    CloseChoice(CloseChoice),
    SearchText(String),
    SearchIncludeText(String),
    SearchToggle(SearchOption),
    /// Runs the search with the form as it is.
    SearchSubmit,
    /// A search came back; `run` is the search it answers.
    SearchDone(u64, Result<SearchResult, String>),
    AskNew(EntryKind),
    AskRename(String),
    AskMove(String),
    AskDelete(String, EntryKind),
    /// The text of the name or destination box of the open dialog.
    DialogText(String),
    DialogConfirm,
    DialogCancel,
    /// An explorer write finished, or was refused with the reason.
    Written(Result<Written, String>),
    DismissNotice,
}

/// The user's choice when closing a tab with unsaved changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseChoice {
    /// Save the file, then close its tab.
    Save,
    /// Discard edits and close the tab.
    Discard,
    /// Keep the tab open.
    Cancel,
}
