//! The state of the Files panel's Dependencies and Pull request tabs.

use std::collections::{BTreeMap, BTreeSet};

use dawsha_devops::flow::{ActionResult, Overview};
use dawsha_devops::prflow::MergeMethod;
use dawsha_services::deps_outdated::{BumpKind, DepsProject};
use dawsha_services::deps_service::CheckedPackages;

use super::FilesBottomPanel;

/// The Dependencies tab: nothing runs until Check for updates is pressed.
#[derive(Debug, Clone, Default)]
pub struct DepsTab {
    /// The package files found; none while they are looked for.
    pub projects: Option<Vec<DepsProject>>,
    pub looking: bool,
    pub project: String,
    pub results: BTreeMap<String, CheckedPackages>,
    pub picked: BTreeSet<String>,
    pub filter: Option<BumpKind>,
    pub checking: bool,
    pub updating: bool,
    pub error: Option<String>,
    /// The packages waiting for the update to be confirmed.
    pub ask: Option<Vec<String>>,
    /// What the last update printed, and whether it worked.
    pub output: Option<(bool, String)>,
}

/// The Pull request tab of the current branch.
#[derive(Debug, Clone, Default)]
pub struct PrTab {
    pub reading: bool,
    pub overview: Option<Overview>,
    pub title: String,
    pub body: String,
    pub base: String,
    pub draft: bool,
    pub busy: bool,
    /// Why the form or the last action was refused, or what it did.
    pub notice: Option<String>,
    pub method: Option<MergeMethod>,
    /// Whether the merge waits to be confirmed.
    pub confirm_merge: bool,
}

/// What a person does on the two tabs.
#[derive(Debug, Clone)]
pub enum ToolTabMsg {
    Found(Result<Vec<DepsProject>, String>),
    Project(String),
    Filter(Option<BumpKind>),
    Pick(String),
    Check,
    Checked(String, Result<CheckedPackages, String>),
    /// Ask before updating these packages.
    Ask(Vec<String>),
    Confirm(bool),
    Updated(String, Result<Vec<String>, String>),
    Read,
    Overview(Overview),
    Title(String),
    Body(String),
    Base(String),
    Draft(bool),
    Create,
    Created(ActionResult),
    Method(MergeMethod),
    Merge,
    MergeConfirm(bool),
    Merged(Result<String, String>),
    Open(String),
    OpenComment(String, u64),
    /// Send the review comments and failed checks to a session.
    Send(Option<dawsha_core::ids::SessionId>),
    SendMenu(bool),
    /// Opens the list of the tabs that do not fit, or closes it when there are none.
    TabsMenu(Vec<FilesBottomPanel>),
}
