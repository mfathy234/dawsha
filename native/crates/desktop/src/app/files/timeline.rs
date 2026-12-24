//! Window requests for searching saved timelines and exporting their results.

use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use crate::timeline_tools;
use dawsha_sessions::Project;
use iced::Task;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Handles timeline search and Markdown export messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::TimelineQuery(query) => app.files.timeline.query = query,
        FilesMsg::TimelineFilter(filter) => app.files.timeline.filter = filter,
        FilesMsg::TimelineAgent(agent) => app.files.timeline.agent = agent,
        FilesMsg::TimelineProject(current_only) => {
            app.files.timeline.current_project_only = current_only
        }
        FilesMsg::TimelineSearch => {
            if let Some(cancel) = app.files.timeline.search_cancel.take() {
                cancel.store(true, Ordering::Relaxed);
            }
            app.files.timeline.generation = app.files.timeline.generation.wrapping_add(1);
            let cancel = Arc::new(AtomicBool::new(false));
            app.files.timeline.search_cancel = Some(Arc::clone(&cancel));
            return Some(search(app, app.files.timeline.generation, cancel));
        }
        FilesMsg::TimelineSearched(generation, result) => {
            if generation != app.files.timeline.generation {
                return Some(Task::none());
            }
            app.files.timeline.search_cancel = None;
            match result {
                Ok(report) => {
                    app.files.timeline.report = Some(report);
                    app.files.timeline.error = None;
                    app.files.timeline.loading = false;
                }
                Err(error) => {
                    app.files.timeline.error = Some(error);
                    app.files.timeline.loading = false;
                }
            }
        }
        FilesMsg::TimelineExport => {
            let Some(report) = app.files.timeline.report.clone() else {
                return Some(Task::none());
            };
            let text = timeline_tools::timeline_markdown(&report, &app.files.timeline.query);
            return Some(export("Export timeline", "timeline.md", text));
        }
        FilesMsg::TranscriptExport(id) => {
            let Some(group) = app
                .files
                .timeline
                .report
                .as_ref()
                .and_then(|report| report.groups.iter().find(|group| group.id == id))
                .cloned()
            else {
                return Some(Task::none());
            };
            return Some(export_transcript(group));
        }
        FilesMsg::TimelineExported(result) => {
            app.files.timeline.notice = Some(result.unwrap_or_else(|error| error));
        }
        _ => return None,
    }
    Some(Task::none())
}

fn search(app: &mut App, generation: u64, cancel: Arc<AtomicBool>) -> Task<Msg> {
    let Some(homes) = app.locations.sessions.clone() else {
        app.files.timeline.loading = false;
        app.files.timeline.error = Some("Could not find the agent session folders.".to_string());
        return Task::none();
    };
    let projects = projects(app);
    let query = app.files.timeline.query.clone();
    let filter = app.files.timeline.filter;
    let agent = app.files.timeline.agent;
    app.files.timeline.loading = true;
    app.files.timeline.error = None;
    crate::work::perform(
        async move {
            timeline_tools::search_timelines_cancellable(
                &homes, &projects, &query, agent, filter, &cancel,
            )
        },
        move |result| Msg::Files(FilesMsg::TimelineSearched(generation, result)),
    )
}

fn projects(app: &App) -> Vec<Project> {
    let mut folders = app.settings.recent_folders.clone();
    if let Some(folder) = &app.files.folder {
        folders.insert(0, folder.clone());
    }
    if app.files.timeline.current_project_only {
        folders = app.files.folder.iter().cloned().collect();
    }
    let mut projects = Vec::new();
    for folder in folders {
        if projects
            .iter()
            .any(|project: &Project| project.folder.eq_ignore_ascii_case(&folder))
        {
            continue;
        }
        let name = PathBuf::from(&folder)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Project")
            .to_string();
        projects.push(Project {
            id: format!("timeline-{}", projects.len()),
            name,
            folder,
        });
    }
    projects
}

fn export(title: &'static str, name: &'static str, text: String) -> Task<Msg> {
    crate::work::perform(
        async move {
            let selected = std::env::var_os("DAWSHA_SAVE_PATH").map(PathBuf::from);
            let selected = if let Some(path) = selected {
                Some(path)
            } else {
                rfd::AsyncFileDialog::new()
                    .set_title(title)
                    .set_file_name(name)
                    .add_filter("Markdown", &["md"])
                    .save_file()
                    .await
                    .map(|handle| handle.path().to_path_buf())
            };
            let Some(target) = selected else {
                return Ok("Export cancelled.".to_string());
            };
            timeline_tools::write_export(&target, &text)?;
            Ok(format!("Exported to {}", target.display()))
        },
        |result| Msg::Files(FilesMsg::TimelineExported(result)),
    )
}

fn export_transcript(group: timeline_tools::TimelineSearchGroup) -> Task<Msg> {
    crate::work::perform(
        async move {
            let selected = std::env::var_os("DAWSHA_SAVE_PATH").map(PathBuf::from);
            let selected = if let Some(path) = selected {
                Some(path)
            } else {
                rfd::AsyncFileDialog::new()
                    .set_title("Export transcript")
                    .set_file_name("transcript.md")
                    .add_filter("Markdown", &["md"])
                    .add_filter("HTML", &["html"])
                    .save_file()
                    .await
                    .map(|handle| handle.path().to_path_buf())
            };
            let Some(target) = selected else {
                return Ok("Export cancelled.".to_string());
            };
            let is_html = target
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("html"));
            let text = if is_html {
                timeline_tools::transcript_html(&group)?
            } else {
                timeline_tools::transcript_markdown(&group)?
            };
            timeline_tools::write_export(&target, &text)?;
            Ok(format!("Exported to {}", target.display()))
        },
        |result| Msg::Files(FilesMsg::TimelineExported(result)),
    )
}
