//! The Files screen's frame: the finder, tab menus, marked rows, the side editor, follow the agent
//! and the questions asked before files change.

use crate::files_ui::ExplorerList;
use dawsha_editor::Selections;
use dawsha_files::EntryKind;
use iced::Point;

use crate::ui::code_editor::{DocumentView, Event};

/// Where the replace in files questions stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceStep {
    Preview,
    Confirm,
}

/// The finder's tabs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FinderTab {
    #[default]
    All,
    Types,
    Files,
    Symbols,
    Commands,
}

pub const FINDER_TABS: [(FinderTab, &str); 5] = [
    (FinderTab::All, "All"),
    (FinderTab::Types, "Types"),
    (FinderTab::Files, "Files"),
    (FinderTab::Symbols, "Symbols"),
    (FinderTab::Commands, "Commands"),
];

/// What the finder was opened as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FinderMode {
    /// Ctrl+P: project files with a preview.
    #[default]
    Quick,
    /// Go to Everything and its filtered forms.
    Goto,
    /// The symbols of the open file.
    FileSymbols,
}

/// A symbol the language server or the outline named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub path: String,
    pub line: usize,
    pub column: usize,
}

/// How a picked entry opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenHow {
    Open,
    NewTab,
    Side,
    Prompt,
    VsCode,
}

/// The finder beside its query, which stays in `go_to_query`.
#[derive(Debug, Clone, Default)]
pub struct Finder {
    pub mode: FinderMode,
    pub tab: FinderTab,
    pub selected: usize,
    pub symbols: Vec<Symbol>,
    pub symbol_run: u64,
    /// The file whose first lines are shown, with those lines.
    pub preview: Option<(String, String)>,
    pub preview_wanted: Option<String>,
    pub projects_open: bool,
    /// The file list a search off the window's thread reads, held between keystrokes.
    pub index: Option<std::sync::Arc<Vec<String>>>,
    /// Which search the shown files belong to; an older answer is dropped.
    pub ranked_run: u64,
}

/// The editor group beside the main one. The main group is always the active tab; this one keeps its
/// own file, scroll and caret, and takes over when it is pressed.
#[derive(Debug, Clone)]
pub struct Split {
    pub other: String,
    pub view: DocumentView,
    pub selections: Selections,
    /// Whether the group with the keyboard is the right hand one.
    pub focused_right: bool,
}

/// A question about several entries of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeQuestion {
    Delete(Vec<(String, EntryKind)>),
    Move { from: Vec<String>, into: String },
}

/// A repository this project's sessions also touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    pub name: String,
    pub folder: String,
    pub known: bool,
}

/// The frame's state.
#[derive(Debug, Default)]
pub struct ShellState {
    pub replace: Option<ReplaceStep>,
    pub finder: Finder,
    pub tab_menu: Option<(String, Point)>,
    pub all_tabs: bool,
    pub marked: Vec<String>,
    pub anchor: Option<String>,
    /// The row a press started on, and where.
    pub drag: Option<(String, Point)>,
    pub drop_into: Option<String>,
    pub question: Option<TreeQuestion>,
    pub split: Option<Split>,
    pub explorer_hidden: bool,
    pub follow: bool,
    pub follow_checked: Option<std::time::Instant>,
    /// The newest agent edit already followed, in milliseconds since the epoch.
    pub followed_at: i64,
    /// A file being opened for the agent, which must not take the keyboard.
    pub quiet_open: Option<String>,
    pub linked: Vec<Linked>,
}

/// Each path that was moved or deleted, with where it went when it moved.
pub type Moved = Vec<(String, Option<String>)>;

/// Messages of the frame.
#[derive(Debug, Clone)]
pub enum ShellMsg {
    ReplaceFocus,
    ReplaceContinue,
    ReplaceCancel,
    FinderOpen(FinderMode, FinderTab, String),
    FinderTabSelect(FinderTab),
    FinderPick(usize, OpenHow),
    FinderPreview(String, String),
    FinderSymbols(u64, Vec<Symbol>),
    FinderRanked(u64, Vec<String>),
    FinderProjects,
    FinderProject(String),
    TabMenu(String),
    TabMenuClose,
    TabClose(String),
    TabsCloseOthers(String),
    TabsCloseRight(String),
    AllTabs(bool),
    ShowTab(String),
    TreePress(String, bool),
    TreeHover(Option<String>),
    /// One of the explorer's lists was scrolled.
    ListScrolled(ExplorerList, f32),
    /// A tree row is picked up.
    TreeDrag(String),
    AskDeleteMarked,
    Answer(bool),
    TreeDone(Result<Moved, (Moved, String)>),
    ExplorerToggle,
    Worktrees,
    BackToSession(usize),
    FollowToggle,
    Followed(String, Option<(String, i64)>),
    OpenSide(String),
    SideClose,
    SideSwap,
    Side(Event),
    LinkedLoaded(String, Vec<Linked>),
    OpenLinked(String),
    NewSessionWith(String),
    CopyMention(String),
}
