//! A release once the person has confirmed it: one step at a time, each reading the host again before it changes
//! anything, and never repeating what is already done.

use crate::release::{check_counts, TOO_MANY_CHECKS};
use crate::watch::WatchCheck;
use serde::{Deserialize, Serialize};

/// How long a release workflow is waited for.
pub const WAIT_MS: u64 = 30 * 60 * 1000;
/// The largest published file that is downloaded to be compared.
pub const DOWNLOAD_LIMIT: u64 = 500 * 1024 * 1024;
const PREFERRED: [&str; 7] = [
    ".exe",
    ".msi",
    ".dmg",
    ".appimage",
    ".deb",
    ".zip",
    ".tar.gz",
];

/// A pull request as the host reports it now.
#[derive(Clone, Debug, Default)]
pub struct PullState {
    pub number: u64,
    pub title: String,
    pub head_sha: String,
    pub head: String,
    pub base: String,
    pub open: bool,
    pub draft: bool,
    /// When the host last saw the pull request change, a push included.
    pub updated_at: String,
    pub conflicts: bool,
    /// Its branch lives in another repository, so it is never deleted.
    pub fork: bool,
    /// Set once it is merged.
    pub merge_sha: Option<String>,
    /// Who approved it.
    pub approved: Vec<String>,
    pub checks: Vec<WatchCheck>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    /// `sha256:...` when the host reports one.
    pub digest: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Published {
    pub id: u64,
    pub url: String,
    pub notes: String,
    pub assets: Vec<Asset>,
}

/// The workflow a tag started, if any.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Workflow {
    Unseen,
    Running,
    Failed,
    Done,
}

/// What a release needs from the code host.
pub trait ReleaseHost {
    fn pull(&self, number: u64) -> Result<PullState, String>;
    fn tag_commit(&self, tag: &str) -> Result<Option<String>, String>;
    /// Merges only while the pull request is still on `head_sha`; the merge commit comes back.
    fn merge(&self, number: u64, head_sha: &str, method: &str) -> Result<String, String>;
    fn create_tag(&self, tag: &str, commit: &str) -> Result<(), String>;
    fn published(&self, tag: &str) -> Result<Option<Published>, String>;
    fn publish(&self, tag: &str, name: &str, notes: &str) -> Result<(), String>;
    fn set_notes(&self, id: u64, notes: &str) -> Result<(), String>;
    fn workflow(&self, commit: &str, tag: &str) -> Result<Workflow, String>;
    fn branch_head(&self, branch: &str) -> Result<Option<String>, String>;
    fn delete_branch(&self, branch: &str) -> Result<(), String>;
    /// Downloads one published file to a temporary folder and returns its SHA-256. The file is never run.
    fn download_sha256(&self, tag: &str, name: &str, limit: u64) -> Result<String, String>;
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Step {
    Merge,
    Tag,
    Publish,
    Check,
    Branch,
}

/// What the download check found. A file that differs is a failed step, never one of these.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Verdict {
    Same { name: String, size: u64 },
    Nothing { why: String },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Shipped {
    pub url: String,
    pub files: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Failure {
    pub step: Step,
    pub message: String,
}

/// One confirmed release and how far it got. It is saved, so a restart shows where it stood.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Run {
    /// `host/owner/repo`, so it never goes on against another repository.
    pub repo: String,
    pub pr: u64,
    pub version: String,
    pub tag: String,
    pub head_sha: String,
    pub branch: String,
    pub base: String,
    pub notes: String,
    pub method: String,
    pub delete_branch: bool,
    /// A workflow makes the release from the tag.
    pub workflow: bool,
    /// The project has checks for pull requests, so none at all means they have not started.
    pub expects_checks: bool,
    pub merge_sha: Option<String>,
    pub tagged: bool,
    pub shipped: Option<Shipped>,
    pub verdict: Option<Verdict>,
    pub branch_note: Option<String>,
    pub failed: Option<Failure>,
    pub wait_until: Option<u64>,
    pub finished_at: Option<u64>,
}

impl Run {
    pub fn next(&self) -> Option<Step> {
        if self.merge_sha.is_none() {
            Some(Step::Merge)
        } else if !self.tagged {
            Some(Step::Tag)
        } else if self.shipped.is_none() {
            Some(Step::Publish)
        } else if self.verdict.is_none() {
            Some(Step::Check)
        } else if self.delete_branch && self.branch_note.is_none() {
            Some(Step::Branch)
        } else {
            None
        }
    }

    /// What did and did not happen, in words.
    pub fn so_far(&self) -> String {
        let (pr, tag) = (self.pr, &self.tag);
        if self.shipped.is_some() {
            match &self.verdict {
                None => format!("{tag} is published. The download was not checked."),
                Some(_) => format!("{tag} is published."),
            }
        } else if self.tagged {
            format!("Pull request {pr} is merged and tagged {tag}. It was not published.")
        } else if self.merge_sha.is_some() {
            format!("Pull request {pr} is merged. It was not tagged and not published.")
        } else {
            "Nothing was tagged or published.".to_owned()
        }
    }
}

/// How one step ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Advance {
    Ran,
    /// The release workflow is not done; ask again later.
    Waiting,
    Failed,
}

/// Does the next step of `run` and records it.
pub fn advance(host: &dyn ReleaseHost, run: &mut Run, now_ms: u64) -> Advance {
    let Some(step) = run.next() else {
        return Advance::Ran;
    };
    run.failed = None;
    let done = match step {
        Step::Merge => merge(host, run).map(|()| true),
        Step::Tag => tag(host, run).map(|()| true),
        Step::Publish => publish(host, run, now_ms),
        Step::Check => check(host, run).map(|()| true),
        Step::Branch => {
            run.branch_note = Some(drop_branch(host, run));
            Ok(true)
        }
    };
    match done {
        Ok(true) => Advance::Ran,
        Ok(false) => Advance::Waiting,
        Err(message) => {
            run.wait_until = None;
            run.failed = Some(Failure { step, message });
            Advance::Failed
        }
    }
}

/// Reads the pull request again: it must be on the commit the person saw, with its checks passed.
fn gate(host: &dyn ReleaseHost, run: &Run) -> Result<PullState, String> {
    let pull = host.pull(run.pr)?;
    if pull.head_sha != run.head_sha {
        return Err("The pull request has new commits since you pressed Release.".into());
    }
    let (_, running, failed) = check_counts(&pull.checks);
    if failed > 0 {
        return Err("A check failed since you pressed Release.".into());
    }
    if pull
        .checks
        .iter()
        .any(|check| check.name == TOO_MANY_CHECKS)
    {
        return Err("There are more than 500 checks, more than Dawsha reads.".into());
    }
    if running > 0 || (run.expects_checks && pull.checks.is_empty()) {
        return Err("The checks have not finished.".into());
    }
    Ok(pull)
}

/// After the merge the checks no longer count, so a workflow the merge started stops nothing. The merge commit
/// still has to be the run's.
fn still_merged(host: &dyn ReleaseHost, run: &Run) -> Result<(), String> {
    if host.pull(run.pr)?.merge_sha != run.merge_sha {
        return Err("The host does not show the merge commit this release is for.".into());
    }
    Ok(())
}

fn merge(host: &dyn ReleaseHost, run: &mut Run) -> Result<(), String> {
    let pull = gate(host, run)?;
    if pull.base != run.base {
        return Err("The pull request now goes into another branch.".into());
    }
    if let Some(sha) = pull.merge_sha {
        run.merge_sha = Some(sha);
        return Ok(());
    }
    if !pull.open || pull.draft {
        return Err("The pull request is closed or a draft.".into());
    }
    if host.tag_commit(&run.tag)?.is_some() {
        return Err(format!("The tag {} already exists.", run.tag));
    }
    match host.merge(run.pr, &run.head_sha, &run.method) {
        Ok(sha) => {
            run.merge_sha = Some(sha);
            Ok(())
        }
        Err(why) => match host.pull(run.pr) {
            Ok(after) if after.merge_sha.is_some() => {
                run.merge_sha = after.merge_sha;
                Ok(())
            }
            Ok(_) => Err(format!("It was not merged. {why}")),
            Err(_) => Err(format!("Dawsha could not tell whether it merged. {why}")),
        },
    }
}

/// Whether the tag stands on the merge commit; a tag anywhere else stops the run.
fn tag_stands(host: &dyn ReleaseHost, run: &Run) -> Result<bool, String> {
    match host.tag_commit(&run.tag)? {
        None => Ok(false),
        Some(commit) if Some(&commit) == run.merge_sha.as_ref() => Ok(true),
        Some(_) => Err(format!(
            "The tag {} already exists on another commit.",
            run.tag
        )),
    }
}

fn tag(host: &dyn ReleaseHost, run: &mut Run) -> Result<(), String> {
    still_merged(host, run)?;
    let commit = run.merge_sha.clone().ok_or("It is not merged.")?;
    if !tag_stands(host, run)? {
        if let Err(why) = host.create_tag(&run.tag, &commit) {
            if !tag_stands(host, run)? {
                return Err(why);
            }
        }
    }
    run.tagged = true;
    Ok(())
}

/// True once the release is published; false while its workflow is still at work.
fn publish(host: &dyn ReleaseHost, run: &mut Run, now_ms: u64) -> Result<bool, String> {
    still_merged(host, run)?;
    if !tag_stands(host, run)? {
        return Err(format!("The tag {} is gone.", run.tag));
    }
    let found = if run.workflow {
        match by_workflow(host, run, now_ms)? {
            Some(found) => found,
            None => return Ok(false),
        }
    } else {
        by_hand(host, run)?
    };
    run.wait_until = None;
    run.shipped = Some(Shipped {
        url: found.url,
        files: found.assets.len(),
    });
    Ok(true)
}

/// The release says what the person confirmed.
fn with_notes(host: &dyn ReleaseHost, run: &Run, found: Published) -> Result<Published, String> {
    if found.notes.trim() != run.notes.trim() {
        host.set_notes(found.id, &run.notes)?;
    }
    Ok(found)
}

fn by_hand(host: &dyn ReleaseHost, run: &Run) -> Result<Published, String> {
    if let Some(found) = host.published(&run.tag)? {
        return with_notes(host, run, found);
    }
    let sent = host.publish(&run.tag, &run.tag, &run.notes);
    match host.published(&run.tag)? {
        Some(found) => Ok(found),
        None => Err(sent
            .err()
            .unwrap_or_else(|| "The release did not appear.".to_owned())),
    }
}

fn by_workflow(
    host: &dyn ReleaseHost,
    run: &mut Run,
    now_ms: u64,
) -> Result<Option<Published>, String> {
    let commit = run.merge_sha.clone().unwrap_or_default();
    let workflow = host.workflow(&commit, &run.tag)?;
    if workflow == Workflow::Failed {
        return Err(
            "The release workflow failed. Run it again on the host, then try again.".into(),
        );
    }
    let found = host.published(&run.tag)?;
    match found {
        Some(found) if workflow != Workflow::Running => with_notes(host, run, found).map(Some),
        _ => {
            let until = *run.wait_until.get_or_insert(now_ms.saturating_add(WAIT_MS));
            if now_ms >= until {
                return Err("The release workflow did not publish within 30 minutes.".into());
            }
            Ok(None)
        }
    }
}

/// The published file worth comparing: an installer before anything else.
fn wanted(assets: &[Asset]) -> Option<&Asset> {
    let rank = |asset: &Asset| {
        let name = asset.name.to_ascii_lowercase();
        let kind = PREFERRED.iter().position(|end| name.ends_with(end));
        (asset.digest.is_none(), kind.unwrap_or(PREFERRED.len()))
    };
    assets
        .iter()
        .filter(|asset| plain_name(&asset.name))
        .min_by_key(|asset| rank(asset))
}

/// A name that is only a file name, with nothing a pattern or a path would read.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && !name.contains(['/', '\\', ':', '*', '?', '[', ']', '{', '}'])
}

fn check(host: &dyn ReleaseHost, run: &mut Run) -> Result<(), String> {
    let found = host
        .published(&run.tag)?
        .ok_or("The release is not there to download.")?;
    let nothing = |why: &str| Verdict::Nothing {
        why: why.to_owned(),
    };
    let verdict = match wanted(&found.assets) {
        None => nothing("The release has no file."),
        Some(asset) if asset.size > DOWNLOAD_LIMIT => nothing("The file is too large to check."),
        Some(asset) => match asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
        {
            None => nothing("The host gives no checksum for the file."),
            Some(expected) => {
                let got = host.download_sha256(&run.tag, &asset.name, DOWNLOAD_LIMIT)?;
                if !got.eq_ignore_ascii_case(expected) {
                    return Err(format!(
                        "{} does not match what the host reports. Do not hand it out.",
                        asset.name
                    ));
                }
                Verdict::Same {
                    name: asset.name.clone(),
                    size: asset.size,
                }
            }
        },
    };
    run.verdict = Some(verdict);
    Ok(())
}

/// Deletes the branch only while it still ends on the released commit. Keeping it never fails a release.
fn drop_branch(host: &dyn ReleaseHost, run: &Run) -> String {
    let name = &run.branch;
    match host.branch_head(name) {
        Ok(None) => format!("The branch {name} is already gone."),
        Ok(Some(head)) if head == run.head_sha => match host.delete_branch(name) {
            Ok(()) => format!("Deleted the branch {name}."),
            Err(_) => format!("The branch {name} could not be deleted."),
        },
        Ok(Some(_)) => format!("Kept the branch {name}: it has newer commits."),
        Err(_) => format!("The branch {name} could not be read, so it was kept."),
    }
}

#[cfg(test)]
#[path = "release_run_tests.rs"]
mod tests;
