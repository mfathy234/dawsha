//! The words the Board puts on its rows and in its notice. Pure, so no window or provider is needed.

use dawsha_devops::model::{PipelineStatus, PullRequest, Reviewer, ReviewerVote};

/// The first word of a name, as rows show people.
pub fn first_name(name: &str) -> String {
    name.split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string()
}

/// "Ana", "Ana and Ben", "Ana, Ben and Cy", or "Ana, Ben and 3 others" past `max` names.
pub fn join_names(names: &[String], max: usize) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        _ if names.len() > max => format!(
            "{} and {} others",
            names[..max.saturating_sub(1)].join(", "),
            names.len() - max.saturating_sub(1)
        ),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Whether you were asked to review and have not yet.
pub fn review_requested_of_me(pull: &PullRequest) -> bool {
    pull.waiting_on_me
        || pull
            .reviewers
            .iter()
            .any(|reviewer| reviewer.is_me && reviewer.vote == ReviewerVote::Waiting)
}

/// A name kept together, so a right-to-left one cannot reorder the words round it.
fn isolated(name: String) -> String {
    format!("\u{2068}{name}\u{2069}")
}

/// The reviewers in a few words, with first names; your own pending review is left to the chip.
pub fn reviewer_brief(reviewers: &[Reviewer]) -> Vec<String> {
    let name = |reviewer: &&Reviewer| {
        if reviewer.is_me {
            return "You".to_string();
        }
        match first_name(&reviewer.name) {
            first if first.is_empty() => "Someone".to_string(),
            first => isolated(first),
        }
    };
    let mut parts = Vec::new();
    for (vote, verb) in [
        (ReviewerVote::RequestChanges, "asked for changes"),
        (ReviewerVote::Approve, "approved"),
        (ReviewerVote::WaitingForAuthor, "is waiting for the author"),
    ] {
        let who: Vec<String> = reviewers
            .iter()
            .filter(|reviewer| reviewer.vote == vote)
            .map(|reviewer| name(&reviewer))
            .collect();
        if !who.is_empty() {
            parts.push(format!("{} {verb}", join_names(&who, 3)));
        }
    }
    let waiting: Vec<String> = reviewers
        .iter()
        .filter(|reviewer| reviewer.vote == ReviewerVote::Waiting && !reviewer.is_me)
        .map(|reviewer| name(&reviewer))
        .collect();
    if !waiting.is_empty() {
        parts.push(format!("waiting on {}", join_names(&waiting, 3)));
    }
    parts
}

/// The value the Build filter holds for a pipeline state.
pub fn build_value(status: PipelineStatus) -> &'static str {
    match status {
        PipelineStatus::Passed => "passed",
        PipelineStatus::Failed => "failed",
        PipelineStatus::Running => "running",
        PipelineStatus::Unknown => "unknown",
    }
}

/// The Board's own wording for a build.
pub fn board_build(status: PipelineStatus) -> &'static str {
    match status {
        PipelineStatus::Passed => "Build passed",
        PipelineStatus::Failed => "Build failed",
        PipelineStatus::Running => "Build running",
        PipelineStatus::Unknown => "No build",
    }
}

/// "Story 412" from "User Story"; "#412" while the type is not known.
pub fn work_short_label(kind: Option<&str>, id: u64) -> String {
    let kind = kind.unwrap_or_default().trim();
    let short = match kind.split_once(char::is_whitespace) {
        Some((first, rest)) if first.eq_ignore_ascii_case("user") => rest.trim_start(),
        _ => kind,
    };
    if short.is_empty() {
        format!("#{id}")
    } else {
        format!("{short} {id}")
    }
}

/// What a story or task says about a pull request that points at it.
pub fn linked_pr_text(id: u64, pull: Option<&PullRequest>) -> String {
    match pull {
        None => format!("PR #{id}"),
        Some(pull) if pull.pipeline == PipelineStatus::Failed => {
            format!("PR #{id}, build failed")
        }
        Some(_) => format!("PR #{id} in review"),
    }
}

/// What could not be read, with the missing permissions said once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folded {
    /// "2 projects can't be read."; empty when nothing was about a missing permission.
    pub lead: String,
    /// "Customers needs Code read permission for pull requests and deployments."
    pub detail: String,
    /// Every other problem, with its project.
    pub others: Vec<String>,
}

/// The missing permissions of each project's problems, as (permission, sections), and the other sentences.
fn split_problem(problem: &str) -> (Vec<(String, Vec<String>)>, String) {
    let sentences: Vec<&str> = problem
        .split(". ")
        .map(|s| s.trim_end_matches('.'))
        .collect();
    let mut missing: Vec<(String, Vec<String>)> = Vec::new();
    let mut others = Vec::new();
    let mut at = 0;
    while at < sentences.len() {
        let section = sentences[at].strip_suffix(" unavailable");
        let permission = sentences
            .get(at + 1)
            .and_then(|next| next.strip_prefix("Missing ")?.strip_suffix(" permission"));
        let (Some(section), Some(permission)) = (section, permission) else {
            if !sentences[at].is_empty() {
                others.push(format!("{}.", sentences[at]));
            }
            at += 1;
            continue;
        };
        let section = section.to_lowercase();
        let section = if section == "deployment repositories" {
            "deployments".to_string()
        } else {
            section
        };
        match missing.iter_mut().find(|(known, _)| known == permission) {
            Some((_, sections)) if !sections.contains(&section) => sections.push(section),
            Some(_) => {}
            None => missing.push((permission.to_string(), vec![section])),
        }
        at += 2;
    }
    (missing, others.join(" "))
}

/// Folds the repeated "X unavailable. Missing Y permission." lines into one sentence per kind of permission.
pub fn fold_notices<'a>(projects: impl IntoIterator<Item = (&'a str, &'a str)>) -> Folded {
    let mut groups: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
    let mut readable = std::collections::BTreeSet::new();
    let mut others = Vec::new();
    for (name, problem) in projects {
        let (missing, rest) = split_problem(problem);
        if !rest.is_empty() {
            others.push(format!("{name}: {rest}"));
        }
        for (permission, sections) in missing {
            readable.insert(name.to_string());
            match groups
                .iter_mut()
                .find(|(known, of, _)| *known == permission && *of == sections)
            {
                Some((_, _, names)) => names.push(name.to_string()),
                None => groups.push((permission, sections, vec![name.to_string()])),
            }
        }
    }
    let detail: Vec<String> = groups
        .iter()
        .map(|(permission, sections, names)| {
            format!(
                "{} {} {permission} permission for {}.",
                join_names(names, 3),
                if names.len() == 1 { "needs" } else { "need" },
                join_names(sections, 99)
            )
        })
        .collect();
    let lead = match readable.len() {
        0 => String::new(),
        1 => "1 project can't be read.".to_string(),
        count => format!("{count} projects can't be read."),
    };
    Folded {
        lead,
        detail: detail.join(" "),
        others,
    }
}
