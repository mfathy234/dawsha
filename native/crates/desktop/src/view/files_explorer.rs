//! The Files layout's explorer tree, its actions, and find-in-files results.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::theme::Palette;
use crate::ui::{self, Kind, Lead, Look, Tone};
use iced::widget::{column, row};
use iced::{Element, Length};

#[path = "files_explorer_sections.rs"]
mod files_explorer_sections;
#[path = "files_explorer_tree.rs"]
mod files_explorer_tree;

use self::files_explorer_tree::{actions, tree};

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// The explorer: actions for the selected entry above the project tree.
pub(super) fn explorer(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut content = column![];
    if let Some(branch) = state
        .listing
        .as_ref()
        .filter(|listing| listing.repo)
        .and(state.scm.status.as_ref())
        .and_then(|status| status.info.branch.as_deref())
    {
        content = content.push(
            ui::list_row(&look, branch.to_string())
                .lead(Lead::Icon(ui::icons::BRANCH))
                .light(),
        );
    }
    let project_open = state.project_section_open.unwrap_or(true);
    let project_name = state
        .folder
        .as_deref()
        .and_then(|folder| std::path::Path::new(folder).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Project".to_string());
    let project_count = state
        .listing
        .as_ref()
        .map_or(0, |listing| listing.files.len());
    content = content
        .push(
            ui::btn(&look, Kind::Default, "Go to file…")
                .icon(ui::icons::SEARCH)
                .hint("Ctrl+P")
                .fill_start()
                .on_press(act(FilesMsg::FocusFileFilter)),
        )
        .push(
            ui::list_row(&look, project_name)
                .lead(Lead::Icon(if project_open {
                    ui::icons::CHEVRON_DOWN
                } else {
                    ui::icons::CHEVRON_RIGHT
                }))
                .trailing(ui::counter(&look, Tone::Muted, project_count.to_string()))
                .on_press(act(FilesMsg::ToggleProjectSection)),
        );
    if project_open {
        content = content.push(actions(state, &look));
    }
    content = content.spacing(ui::tokens::SP1).height(Length::Fill);
    if let Some(notice) = &state.notice {
        let severity = if notice.starts_with("Could not") || notice.starts_with("Choose") {
            ui::Severity::Error
        } else {
            ui::Severity::Info
        };
        content = content.push(ui::callout(
            &look,
            severity,
            notice.clone(),
            Some(
                ui::btn(&look, Kind::Ghost, "Dismiss")
                    .on_press(act(FilesMsg::DismissNotice))
                    .into(),
            ),
        ));
    }
    let changes = state.scm.status.as_ref().map_or(0, |status| {
        status
            .info
            .files
            .iter()
            .filter(|file| file.index != '.' || file.worktree != '.' || file.untracked)
            .count()
    });
    if project_open {
        content = content
            .push(
                ui::field(&look, "Filter files", &state.file_filter)
                    .id(crate::files_ui::file_filter_id())
                    .search()
                    .on_input(|filter| act(FilesMsg::FilterFiles(filter))),
            )
            .push(tree(state, &look));
    }
    let changes_toggle = ui::icon_ink(
        &look,
        if state.changes_section_open {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_RIGHT
        },
        14.0,
        ui::Ink::Text3,
    );
    content = content.push(
        ui::list_row(&look, "Changes")
            .lead(Lead::Element(changes_toggle))
            .trailing(ui::counter(&look, Tone::Muted, changes.to_string()))
            .on_press(act(FilesMsg::ToggleChangesSection)),
    );
    if state.changes_section_open {
        if let Some(status) = &state.scm.status {
            for file in &status.info.files {
                let path = file.path.clone();
                content = content.push(
                    ui::list_row(&look, file.path.clone())
                        .lead(Lead::Icon(ui::icons::FILE))
                        .compact()
                        .on_press(act(FilesMsg::ScmSelect(path))),
                );
            }
        }
    }
    let sessions_toggle = ui::icon_ink(
        &look,
        if state.open_sessions_section_open {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_RIGHT
        },
        14.0,
        ui::Ink::Text3,
    );
    let refresh_sessions = ui::icon_btn(
        &look,
        ui::icons::REFRESH,
        "Refresh open session files",
        ui::IconSize::Sm,
        false,
        Some(act(FilesMsg::OpenSessionsRefresh)),
    );
    content = content.push(
        ui::list_row(&look, "Open in sessions")
            .lead(Lead::Element(sessions_toggle))
            .trailing(
                row![
                    refresh_sessions,
                    ui::counter(
                        &look,
                        Tone::Muted,
                        state.open_session_files.len().to_string(),
                    ),
                ]
                .spacing(ui::tokens::SP1),
            )
            .on_press(act(FilesMsg::ToggleOpenSessionsSection)),
    );
    if state.open_sessions_section_open {
        if state.open_sessions_loading {
            content = content.push(ui::loading(&look, "Looking at your sessions…"));
        } else if let Some(error) = &state.open_sessions_error {
            content = content.push(ui::callout(
                &look,
                ui::Severity::Error,
                error.clone(),
                Some(
                    ui::btn(&look, Kind::Ghost, "Retry")
                        .on_press(act(FilesMsg::OpenSessionsRefresh))
                        .into(),
                ),
            ));
        } else if state.open_session_files.is_empty() {
            content = content.push(ui::empty_line(
                &look,
                "No open session has edited a file yet.",
            ));
        } else {
            for file in &state.open_session_files {
                content = content.push(
                    ui::list_row(&look, file.path.clone())
                        .lead(Lead::Icon(ui::icons::FILE))
                        .meta(file.sessions.join(", "))
                        .compact()
                        .on_press(act(FilesMsg::Open(file.path.clone(), None))),
                );
            }
        }
    }
    ui::region(p.surface, content)
        .padding(ui::tokens::SP3)
        .into()
}

/// Draws the project search results.
pub(super) fn search(state: &FilesState, palette: Palette) -> Element<'_, Msg> {
    files_explorer_sections::search(state, palette)
}

/// Draws the selected file's local history.
pub(super) fn history(state: &FilesState, palette: Palette) -> Element<'_, Msg> {
    files_explorer_sections::history(state, palette)
}

/// Draws project configuration values.
pub(super) fn config(state: &FilesState, palette: Palette) -> Element<'_, Msg> {
    files_explorer_sections::config(state, palette)
}

/// Draws available Git checkouts.
pub(super) fn workspaces(state: &FilesState, palette: Palette) -> Element<'_, Msg> {
    files_explorer_sections::workspaces(state, palette)
}
