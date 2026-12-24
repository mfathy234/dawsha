//! The Skills tab's view-model: which kind and agent it shows, the search, and the sentences the tab writes about them.

use dawsha_skills::{
    filter_skills, BulkSkillExport, InstallState, SkillEntry, SkillQuery, SkillStatus,
};

/// Whether the tab lists skills or agent definitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkillKind {
    /// Installed skills.
    #[default]
    Skill,
    /// Installed agent definitions.
    Agent,
}

impl SkillKind {
    /// The kind key the inventory uses.
    pub fn key(self) -> &'static str {
        match self {
            Self::Skill => "skill",
            Self::Agent => "agent",
        }
    }

    /// The label of this kind's segment.
    pub fn label(self) -> &'static str {
        match self {
            Self::Skill => "Installed skills",
            Self::Agent => "Installed agents",
        }
    }

    /// The plural noun used in the sentences.
    pub fn noun(self) -> &'static str {
        match self {
            Self::Skill => "skills",
            Self::Agent => "agents",
        }
    }

    /// The singular noun used in the sentences.
    pub fn singular(self) -> &'static str {
        match self {
            Self::Skill => "skill",
            Self::Agent => "agent",
        }
    }
}

/// Which AI provider's items the tab lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkillFilter {
    /// Every provider.
    #[default]
    All,
    /// Claude Code's items.
    Claude,
    /// Codex's items.
    Codex,
    /// Items shared between agents.
    Shared,
}

impl SkillFilter {
    /// Every filter, in the order the tab shows them.
    pub const ALL: [SkillFilter; 4] = [Self::All, Self::Claude, Self::Codex, Self::Shared];

    /// The agent key the inventory uses.
    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Shared => "shared",
        }
    }

    /// The label of this filter's button.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Shared => "Shared",
        }
    }
}

/// The items the tab shows for a kind, provider and search text, in the inventory's order.
pub fn visible(
    entries: &[SkillEntry],
    kind: SkillKind,
    filter: SkillFilter,
    search: &str,
) -> Vec<SkillEntry> {
    filter_skills(
        entries,
        &SkillQuery {
            kind: kind.key().to_string(),
            agent: filter.key().to_string(),
            query: search.to_string(),
        },
    )
}

/// The sentence for the empty list: names the search or the filter that hides everything, if either does.
pub fn empty_line(kind: SkillKind, filter: SkillFilter, search: &str) -> String {
    let why = if !search.trim().is_empty() {
        "this search"
    } else if filter != SkillFilter::All {
        "this filter"
    } else {
        return format!("No {} installed yet.", kind.noun());
    };
    format!("No {} found for {why}.", kind.noun())
}

/// The label of the export button for the visible items, such as "Export all 3 skills".
pub fn export_label(count: usize, kind: SkillKind, filter: SkillFilter) -> String {
    if count == 0 {
        return format!("Export {}", kind.noun());
    }
    let noun = if count == 1 {
        kind.singular()
    } else {
        kind.noun()
    };
    match filter {
        SkillFilter::All => format!("Export all {count} {noun}"),
        SkillFilter::Claude => format!("Export {count} Claude {noun}"),
        SkillFilter::Codex => format!("Export {count} Codex {noun}"),
        SkillFilter::Shared => format!("Export {count} shared {noun}"),
    }
}

/// The sentence after an export: where the items went, and what was skipped.
pub fn export_summary(result: &BulkSkillExport) -> String {
    let done = format!(
        "Exported {} to {}.",
        result.exported,
        result.folder.display()
    );
    if result.skipped.is_empty() {
        return done;
    }
    let first: Vec<String> = result
        .skipped
        .iter()
        .take(2)
        .map(|skip| format!("{} ({})", skip.name, skip.reason))
        .collect();
    let more = if result.skipped.len() > 2 {
        format!(" and {} more", result.skipped.len() - 2)
    } else {
        String::new()
    };
    format!(
        "{done} Skipped {}: {}{more}.",
        result.skipped.len(),
        first.join(", ")
    )
}

/// The line under a row's name: who it belongs to and where it lives.
pub fn meta_line(entry: &SkillEntry) -> String {
    let who = match entry.agent.as_str() {
        "shared" => "Shared",
        "claude" => "Claude Code",
        "codex" => "Codex",
        other => other,
    };
    let scope = match entry.project.as_ref() {
        Some(project) => project.display().to_string(),
        None if entry.scope == "user" => "Your computer".to_string(),
        None => entry.scope.clone(),
    };
    format!("{who} · {scope}")
}

/// One agent's Dawsha skill state, in the words the settings use.
fn state_words(state: &InstallState) -> &'static str {
    match state {
        InstallState::Installed => "installed",
        InstallState::Outdated => "installed, an older copy",
        InstallState::Missing => "not installed",
    }
}

/// Both agents' Dawsha skill state: "Claude: installed. Codex: not installed."
pub fn install_summary(status: &SkillStatus) -> String {
    format!(
        "Claude: {}. Codex: {}.",
        state_words(&status.claude),
        state_words(&status.codex)
    )
}

/// The agents that have the Dawsha skill installed, named for a sentence: "Claude, Codex", or "every agent" when none
/// is known to have it.
pub fn installed_agents(status: Option<&SkillStatus>) -> String {
    let names: Vec<&str> = [
        status
            .is_some_and(|s| s.claude != InstallState::Missing)
            .then_some("Claude"),
        status
            .is_some_and(|s| s.codex != InstallState::Missing)
            .then_some("Codex"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if names.is_empty() {
        "every agent".to_string()
    } else {
        names.join(", ")
    }
}

/// True when either agent has the Dawsha skill installed, in any version.
pub fn skill_installed(status: &SkillStatus) -> bool {
    status.claude != InstallState::Missing || status.codex != InstallState::Missing
}

/// True when both agents have the current Dawsha skill.
pub fn skill_current(status: &SkillStatus) -> bool {
    status.claude == InstallState::Installed && status.codex == InstallState::Installed
}
