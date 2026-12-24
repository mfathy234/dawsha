//! The Source control screen's own state: ticks, open folders and pop-ups, its dialogs and the image comparison.

use super::FilesMsg;
use iced::widget::image::Handle;
use std::collections::BTreeSet;

/// What the panel and its diff keep beside the repository status.
#[derive(Debug, Clone, Default)]
pub struct ScmPanel {
    /// Files ticked as viewed.
    pub viewed: BTreeSet<String>,
    /// Folders of new files that are expanded.
    pub open_folders: BTreeSet<String>,
    /// The pop-up open at a point of the window.
    pub menu: Option<(ScmMenu, iced::Point)>,
    /// The commit dialog, while it is open.
    pub commit: Option<CommitDraft>,
    /// Whether the new branch dialog is open.
    pub new_branch: bool,
    /// Whether the session's changes are folded away.
    pub session_folded: bool,
    /// The changed image shown in place of a text diff.
    pub image: Option<ImageView>,
    /// Whether every checkout's changes are listed instead of this one's.
    pub all: bool,
    /// The checkouts with changes; none while they are read.
    pub groups: Option<Vec<ReviewGroup>>,
    /// The comment open in a text box, as a new or an edited draft.
    pub editing: Option<crate::review_drafts::ReviewDraft>,
    /// The overall note for the agent.
    pub note: String,
    /// Whether the note field shows.
    pub note_open: bool,
    /// Whether the comments list is folded.
    pub comments_folded: bool,
    /// The comment waiting for a delete confirmation, and the words that name it.
    pub pending_delete: Option<(String, String)>,
    /// Who read or edited which files; none while the session logs are read.
    pub touches: Option<crate::app::files::touches::Touches>,
    /// Whether the commit details show the file as that commit left it, in place of its diff.
    pub commit_text: bool,
    /// The commit's diffs are shown in one column.
    pub commit_inline: bool,
    /// The whole diff of the file on show was asked for.
    pub commit_full: bool,
    /// Which session most likely wrote the lines of the chosen file.
    pub blame: Option<(String, Vec<dawsha_status::activity::BlameSource>)>,
}

/// An agent session working in a checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewSession {
    pub session: dawsha_core::ids::SessionId,
    pub title: String,
    pub kind: crate::pane::Kind,
    pub folder: String,
}

/// One changed file of a checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewFile {
    pub path: String,
    pub letter: char,
    pub added: Option<u64>,
    pub removed: Option<u64>,
}

/// One checkout with uncommitted changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewGroup {
    pub folder: String,
    pub main: bool,
    pub branch: String,
    pub files: Vec<ReviewFile>,
    pub sessions: Vec<ReviewSession>,
}

/// One pop-up of the Source control screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScmMenu {
    /// The review actions, for this file when there is one.
    More(Option<String>),
    /// The actions of a folded folder of new files.
    Folder(String),
    /// The actions of one change of a file's diff.
    Hunk(String, usize),
    /// Which session the comments go to.
    Send,
}

/// The commit dialog's text and ticks.
#[derive(Debug, Clone, Default)]
pub struct CommitDraft {
    /// The message as typed.
    pub message: String,
    /// Files left out of the commit.
    pub excluded: BTreeSet<String>,
    /// Whether git is running.
    pub busy: bool,
    /// Why git refused the last attempt.
    pub error: Option<String>,
    /// The commit was made and only the push failed.
    pub unpushed: bool,
}

/// A changed image, and the version on main once it is read.
#[derive(Debug, Clone)]
pub struct ImageView {
    /// The project path.
    pub path: String,
    /// The working file, once read.
    pub now: Option<Handle>,
    /// The working file's size in bytes.
    pub size: usize,
    /// The committed version; none for a new file.
    pub base: Option<Handle>,
    /// Whether the two are being compared.
    pub comparing: bool,
    /// Where the dividing line stands, in percent.
    pub split: u8,
    /// Why the file could not be read.
    pub error: Option<String>,
}

/// The working bytes of an image and the committed ones.
pub type ImagePair = (Vec<u8>, Option<Vec<u8>>);

/// What a person does on the Source control screen.
#[derive(Debug, Clone)]
pub enum ScmUi {
    /// Show a changed file: its tab and its diff.
    Open(String),
    /// Tick or untick a file as viewed.
    Viewed(String, bool),
    /// Move to the next (true) or previous changed file.
    Step(bool),
    /// Expand or fold a folder of new files.
    Folder(String),
    /// Open a pop-up at the pointer.
    Menu(ScmMenu),
    /// Close the pop-up.
    MenuClose,
    /// Run a pop-up's choice.
    Pick(Box<FilesMsg>),
    /// Open the commit dialog.
    CommitOpen,
    /// Type the commit message.
    CommitMessage(String),
    /// Include or leave out a file.
    CommitTick(String),
    /// Commit the ticked files.
    CommitRun,
    /// Ask about discarding the ticked files.
    DiscardTicked,
    /// Git finished committing.
    CommitDone(Result<String, String>),
    /// Commit the ticked files, then push.
    CommitPushRun,
    /// Git finished: the new hash, and why the push failed if it did.
    CommitPushDone(Result<(String, Option<String>), String>),
    /// Push the commit whose push failed.
    PushAgain,
    /// The push alone finished.
    PushAgainDone(Result<(), String>),
    /// Switch the commit details between the diff and the file at that commit.
    CommitText,
    /// Show another file of the commit.
    CommitShow(String),
    /// Ask for the whole diff of the file on show.
    CommitFull,
    /// Show the commit's diffs in one column, or side by side.
    CommitInline(bool),
    /// A file of the commit was read: the commit, the path and whether the whole diff was asked for.
    CommitPart(
        String,
        String,
        bool,
        Result<crate::app::files::history::CommitPart, String>,
    ),
    /// The session logs were read for who touched which files.
    Touched(crate::app::files::touches::Touches),
    /// Close the commit dialog.
    CommitClose,
    /// Open or close the new branch dialog.
    NewBranch(bool),
    /// Create the typed branch and switch to it.
    NewBranchCreate,
    /// Close one commit's details.
    DetailClose,
    /// Copy text to the clipboard.
    Copy(String),
    /// Fold or unfold the session's changes.
    SessionFold,
    /// Clear the latest feedback line.
    Dismiss,
    /// An image and its committed version were read.
    ImageRead(String, Result<ImagePair, String>),
    /// Compare an image with main, from a menu.
    ImageCompare(String),
    /// Switch between the comparison and the image.
    ImageToggle,
    /// Move the dividing line.
    ImageSplit(u8),
    /// List this checkout's changes (false) or every checkout's (true).
    Scope(bool),
    /// The checkouts with changes were read.
    Groups(Vec<ReviewGroup>),
    /// Open a file of another checkout.
    OpenAcross(String, String),
    /// Show a session.
    Jump(dawsha_core::ids::SessionId),
    /// Start a comment on a line of the chosen file.
    CommentAdd(String, usize),
    /// Edit a saved comment.
    CommentEdit(String),
    CommentText(String),
    CommentSave,
    CommentCancel,
    /// Ask before deleting a comment.
    CommentDelete(String),
    CommentDeleteConfirm(bool),
    /// Show the file and line a comment is on.
    CommentJump(String),
    CommentsFold,
    NoteToggle,
    Note(String),
    /// Add the comments and the note to a session's input.
    Send(Option<dawsha_core::ids::SessionId>),
    /// The session logs were read for who wrote the chosen file's lines.
    Blame(String, Vec<dawsha_status::activity::BlameSource>),
}

impl ReviewGroup {
    /// The group's heading: the main checkout, else its session's title or its branch.
    pub fn heading(&self) -> &str {
        if self.main {
            return "Main checkout";
        }
        match self.sessions.first() {
            Some(session) => &session.title,
            None if !self.branch.is_empty() => &self.branch,
            None => &self.folder,
        }
    }
}

/// The letter a changed file is marked with: new and added files share the A.
pub fn letter_code(file: &dawsha_git::GitFileEntry) -> char {
    if file.untracked {
        'A'
    } else if file.conflicted {
        '!'
    } else if "MADRCT".contains(file.index) {
        file.index
    } else if "MADRCT".contains(file.worktree) {
        file.worktree
    } else {
        'M'
    }
}
