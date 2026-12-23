//! The rows of the recording picker.

use super::super::{App, Msg};
use crate::commands::Command;

/// One row per recording, newest first, found by title, project, agent or date.
pub(super) fn items(app: &App) -> Vec<Command> {
    let entries = app.panel.recordings.entries.as_deref().unwrap_or_default();
    entries
        .iter()
        .map(|entry| {
            let title = [entry.title.trim(), entry.project_name.trim()]
                .into_iter()
                .find(|words| !words.is_empty())
                .unwrap_or("Untitled session");
            let agent = dawsha_system::agent_label(&entry.agent);
            let when = chrono::DateTime::from_timestamp_millis(entry.started_at)
                .map(|at| at.with_timezone(&chrono::Local))
                .map_or_else(String::new, |at| at.format("%b %-d %H:%M").to_string());
            let project = entry.project_name.trim();
            let kind = crate::pane::kind_of(&entry.agent);
            let length = entry.ended_at.map_or_else(
                || "recording now".to_string(),
                |ended| {
                    let seconds = (ended - entry.started_at).max(0) / 1_000;
                    format!("{}:{:02}", seconds / 60, seconds % 60)
                },
            );
            let size = crate::recordings::size_text(entry.bytes);
            Command {
                id: format!("recording:{}", entry.id),
                title: title.to_string(),
                group: "Recordings",
                keywords: Some(format!("{project} {agent} {when}")),
                hint: Some(
                    [project, when.as_str(), length.as_str(), size.as_str()]
                        .into_iter()
                        .filter(|words| !words.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                ),
                mark: Some(kind).filter(|kind| *kind != crate::pane::Kind::Shell),
                search_only: false,
                keys: Vec::new(),
                scope_grid: false,
                run: vec![Msg::ReadRecording(entry.id.clone())],
            }
        })
        .collect()
}
