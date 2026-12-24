//! The Skills, Artifacts and Pull requests cards.

use super::{card, clock, empty, now_ms};
use crate::app::Msg;
use crate::panel::{ChatCard, InChatMsg, RowAction, SessionState};
use crate::ui::{self, icons, Ink, Lead, Look, Tone};
use dawsha_agents::inventory::{is_artifact_url, ArtifactEntry, PullRequest, SkillUse};
use iced::widget::{row, Column};
use iced::Element;

pub(super) fn skills_card(look: &Look, state: &SessionState, root: &str) -> Element<'static, Msg> {
    let skills = &state.inventory.skills;
    let mut content = Column::new();
    if skills.is_empty() {
        content = content.push(empty(look, "No skills used yet."));
    } else {
        let mut chips = row![].spacing(ui::tokens::SP2);
        for skill in skills {
            let slash = if skill.typed { "/" } else { "" };
            let label = format!("{slash}{} ×{}", ui::fit_text(&skill.name, 26), skill.uses);
            let menu = Msg::InChat(InChatMsg::Menu(skill_entries(skill, root)));
            let moved = state.ui.moved(&format!("skill:{}", skill.name));
            let chip = ui::chip(look, Tone::Neutral, label).on_press(menu);
            chips = chips.push(ui::live::arrived(look, chip, moved));
        }
        content = content.push(
            iced::widget::container(chips.wrap()).padding([ui::tokens::SP1, ui::tokens::SP3]),
        );
    }
    let count = if skills.is_empty() {
        String::new()
    } else {
        skills.len().to_string()
    };
    card(look, state, ChatCard::Skills, count, false, content)
}

fn skill_entries(skill: &SkillUse, root: &str) -> Vec<(String, RowAction)> {
    let mut entries = Vec::new();
    if let Some(inside) = super::inside(root, &skill.path) {
        let open = RowAction::OpenInFiles(root.to_owned(), inside);
        entries.push(("Open in Files".into(), open));
    }
    if !skill.path.is_empty() {
        let copy = RowAction::Copy(skill.path.clone());
        entries.push(("Copy SKILL.md path".into(), copy));
    }
    let copy = RowAction::Copy(skill.name.clone());
    entries.push(("Copy skill name".into(), copy));
    entries
}

pub(super) fn artifacts_card(
    look: &Look,
    state: &SessionState,
    root: &str,
) -> Element<'static, Msg> {
    let artifacts = &state.inventory.artifacts;
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if artifacts.is_empty() {
        content = content.push(empty(look, "No artifacts published yet."));
    }
    for artifact in artifacts {
        content = content.push(artifact_row(look, state, artifact, root));
    }
    let count = if artifacts.is_empty() {
        String::new()
    } else {
        artifacts.len().to_string()
    };
    let warn = artifacts.iter().any(|artifact| artifact.failed);
    card(look, state, ChatCard::Artifacts, count, warn, content)
}

/// The three dots at the end of a row that already opens on press.
fn more(look: &Look, entries: Vec<(String, RowAction)>) -> Element<'static, Msg> {
    ui::icon_btn(
        look,
        icons::MORE,
        "More actions",
        ui::IconSize::Sm,
        false,
        Some(Msg::InChat(InChatMsg::Menu(entries))),
    )
}

fn artifact_row(
    look: &Look,
    state: &SessionState,
    artifact: &ArtifactEntry,
    root: &str,
) -> Element<'static, Msg> {
    let name = dawsha_timeline::timeline::basename(&artifact.file);
    let title = [artifact.title.as_str(), name, "Artifact"]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or("Artifact");
    let at = clock(artifact.last_at_ms);
    let meta = if artifact.deleted {
        format!("Deleted {at}")
    } else if artifact.failed {
        format!("Last publish failed {at}")
    } else if artifact.publishes > 1 {
        match artifact.publishes - 1 {
            1 => format!("Updated once, {at}"),
            times => format!("Updated {times} times, last {at}"),
        }
    } else {
        format!("Published {at}")
    };
    let mut row = ui::list_row(look, title.to_string())
        .lead(Lead::Icon(icons::LAYOUT))
        .dense(state.ui.compact)
        .secondary(meta);
    let mut entries = Vec::new();
    let link = !artifact.deleted && is_artifact_url(&artifact.url);
    if link {
        let copy = RowAction::Copy(artifact.url.clone());
        entries.push(("Copy link".into(), copy));
        row = row.on_press(Msg::OpenExternal(artifact.url.clone()));
    }
    if let Some(inside) = super::inside(root, &artifact.file) {
        let open = RowAction::OpenInFiles(root.to_owned(), inside);
        entries.push(("Open file in Files".into(), open));
    }
    if !entries.is_empty() {
        row = row.trailing(more(look, entries));
    }
    super::live_row(look, state, &format!("artifact:{}", artifact.key), row)
}

pub(super) fn pulls_card(look: &Look, state: &SessionState) -> Element<'static, Msg> {
    let pulls = &state.inventory.pulls;
    // One only linked or looked at may well be open: only a merge or a close puts it away.
    let (current, earlier): (Vec<_>, Vec<_>) = pulls
        .iter()
        .partition(|pull| !matches!(pull.state.as_str(), "merged" | "closed"));
    let open = current.iter().filter(|pull| pull.state == "opened").count();
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if pulls.is_empty() {
        content = content
            .push(empty(look, "No pull requests yet."))
            .push(empty(
                look,
                "They appear when this chat opens, checks or merges one, or links it.",
            ));
    } else if current.is_empty() {
        content = content.push(empty(look, "Nothing open right now."));
    }
    for pull in &current {
        content = content.push(pull_row(look, state, pull));
    }
    if !earlier.is_empty() {
        let chevron = if state.ui.earlier_open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        content = content.push(
            ui::list_row(look, format!("Earlier ({})", earlier.len()))
                .light()
                .dense(state.ui.compact)
                .lead(Lead::Icon(chevron))
                .on_press(Msg::InChat(InChatMsg::Earlier)),
        );
        if state.ui.earlier_open {
            for pull in &earlier {
                content = content.push(pull_row(look, state, pull));
            }
        }
    }
    let count = if open > 0 {
        format!("{open} open of {}", pulls.len())
    } else if !pulls.is_empty() {
        pulls.len().to_string()
    } else {
        String::new()
    };
    card(look, state, ChatCard::Pulls, count, false, content)
}

/// The host's short name, the repository and the number a pull request link names.
fn pull_parts(url: &str) -> Option<(&'static str, String, &str)> {
    let path = url.strip_prefix("https://")?;
    let mut parts = path.split('/');
    let host = parts.next()?;
    let parts = parts.collect::<Vec<_>>();
    match parts.as_slice() {
        [owner, repository, "pull", number] if host == "github.com" => {
            Some(("GH", format!("{owner}/{repository}"), number))
        }
        [.., repository, "pullrequest", number] => Some(("AZ", (*repository).to_string(), number)),
        _ => None,
    }
}

fn ago(at_ms: i64) -> String {
    let minutes = now_ms().saturating_sub(at_ms) / 60_000;
    match minutes {
        _ if at_ms <= 0 => String::new(),
        ..=0 => "just now".to_string(),
        1..=59 => format!("{minutes} min ago"),
        60..=1439 => format!("{} h ago", minutes / 60),
        1440..=2879 => "yesterday".to_string(),
        _ => format!("{} d ago", minutes / 1440),
    }
}

fn pull_row(look: &Look, state: &SessionState, pull: &PullRequest) -> Element<'static, Msg> {
    let (icon, ink) = match pull.state.as_str() {
        "merged" => (icons::PR_MERGED, Ink::Done),
        "closed" => (icons::PR_CLOSED, Ink::Danger),
        "opened" => (icons::PR_OPEN, Ink::Accent),
        _ => (icons::PR_OPEN, Ink::Text3),
    };
    let compact = state.ui.compact;
    let parts = pull_parts(&pull.url);
    let named = parts.as_ref().map_or_else(
        || pull.url.clone(),
        |(_, repository, number)| format!("{repository} #{number}"),
    );
    let title = if pull.title.is_empty() {
        named.clone()
    } else {
        pull.title.clone()
    };
    let mut meta = parts
        .as_ref()
        .map_or_else(String::new, |(host, _, _)| format!("{host} "));
    meta.push_str(&named);
    let word = pull.state.as_str();
    meta.push_str(&format!(" · {word} {}", ago(pull.last_at_ms)));
    let mut row = ui::list_row(look, title)
        .lead(ui::Lead::Element(ui::icon_ink(
            look,
            icon,
            ui::tokens::ICON_MD,
            ink,
        )))
        .dense(compact)
        .secondary(meta.trim_end().to_string());
    if crate::external::is_web_url(&pull.url) {
        row = row.on_press(Msg::OpenExternal(pull.url.clone()));
        let copy = RowAction::Copy(pull.url.clone());
        row = row.trailing(more(look, vec![("Copy link".into(), copy)]));
    }
    super::live_row(look, state, &format!("pull:{}", pull.url), row)
}
