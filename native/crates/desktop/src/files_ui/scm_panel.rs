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
    /// Git finished committing.
    CommitDone(Result<String, String>),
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
}
