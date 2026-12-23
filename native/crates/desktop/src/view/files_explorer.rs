//! The Files layout's explorer: project and branch pickers, the tree and the changed and open files.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState, LocationMenu};
use crate::theme::Palette;
use crate::ui::{self, Kind, Lead, Look, Tone};
use iced::widget::{column, container, row};
use iced::{Element, Length};

#[path = "files_explorer_sections.rs"]
mod files_explorer_sections;
#[path = "files_explorer_tree.rs"]
mod files_explorer_tree;

use self::files_explorer_tree::{actions, flat_row, tree};

/// More rows than this in the two lower sections scroll on their own.
const LOWER_ROWS: usize = 6;
const LOWER_HEIGHT: f32 = 230.0;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// The explorer column.
pub(super) fn explorer(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let project_open = state.project_section_open.unwrap_or(true);
    let project_name = project_name(state);
    let mut content = loc_head(state, &look).height(Length::Fill);
    content = content.push(ui::seam(&look)).push(
        ui::btn(&look, Kind::Default, "Go to file…")
            .icon(ui::icons::SEARCH)
            .hint("Ctrl+P")
            .fill_start()
            .on_press(act(FilesMsg::FocusFileFilter)),
    );
    if let Some(notice) = &state.notice {
        content = content.push(notice_line(&look, notice));
    }
    content = content.push(
        ui::list_row(&look, project_name)
            .lead(chevron(&look, project_open))
            .compact()
            .on_press(act(FilesMsg::ToggleProjectSection)),
    );
    if project_open {
        content = content
            .push(actions(state, &look))
            .push(
                ui::field(&look, "Filter files", &state.file_filter)
                    .id(crate::files_ui::file_filter_id())
                    .search()
                    .on_input(|filter| act(FilesMsg::FilterFiles(filter))),
            )
            .push(container(tree(state, &look)).height(Length::Fill));
    } else {
        content = content.push(iced::widget::Space::new().height(Length::Fill));
    }
    content = content.push(lower(state, &look));
    ui::region(p.chrome, content)
        .padding(ui::tokens::SP3)
        .into()
}

fn project_name(state: &FilesState) -> String {
    state
        .folder
        .as_deref()
        .and_then(|folder| std::path::Path::new(folder).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Project".to_string())
}

/// The project and branch pickers above the column, shared with Source control.
pub(super) fn loc_head<'a>(state: &FilesState, look: &Look) -> iced::widget::Column<'a, Msg> {
    let mut content = column![picker(
        look,
        ui::icons::FOLDER,
        project_name(state),
        LocationMenu::Project
    )]
    .spacing(ui::tokens::SP1);
    if let Some(branch) = state
        .listing
        .as_ref()
        .filter(|listing| listing.repo)
        .and(state.scm.status.as_ref())
        .and_then(|status| status.info.branch.clone())
    {
        content = content.push(picker(
            look,
            ui::icons::BRANCH,
            branch,
            LocationMenu::Branch,
        ));
    }
    content
}

fn picker<'a>(
    look: &Look,
    icon: ui::icons::Icon,
    label: String,
    menu: LocationMenu,
) -> Element<'a, Msg> {
    ui::list_row(look, label)
        .lead(Lead::Icon(icon))
        .trailing(ui::icon_ink(
            look,
            ui::icons::CHEVRON_DOWN,
            14.0,
            ui::Ink::Text3,
        ))
        .light()
        .compact()
        .on_press(act(FilesMsg::LocationToggle(menu)))
        .into()
}

fn chevron<'a>(look: &Look, open: bool) -> Lead<'a, Msg> {
    Lead::Element(ui::icon_ink(
        look,
        if open {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_RIGHT
        },
        14.0,
        ui::Ink::Text3,
    ))
}

fn notice_line<'a>(look: &Look, notice: &str) -> Element<'a, Msg> {
    let failed = notice.starts_with("Could not")
        || notice.starts_with("Choose")
        || notice.contains("cannot be written");
    let ink = if failed {
        ui::Ink::Danger
    } else {
        ui::Ink::Text2
    };
    row![
        container(ui::tc(look, ui::Role::Secondary, ink, notice.to_string())).width(Length::Fill),
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Dismiss",
            ui::IconSize::Sm,
            false,
            Some(act(FilesMsg::DismissNotice)),
        ),
    ]
    .spacing(ui::tokens::SP1)
    .padding([0.0, ui::tokens::SP2])
    .into()
}

/// The Changes and Open in sessions sections, at the foot of the column.
fn lower(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let changed = state.scm.status.as_ref().map_or_else(Vec::new, |status| {
        status
            .info
            .files
            .iter()
            .filter(|file| file.index != '.' || file.worktree != '.' || file.untracked)
            .collect()
    });
    let mut rows = 0;
    let mut content = column![ui::list_row(look, "Changes")
        .lead(chevron(look, state.changes_section_open))
        .compact()
        .trailing(ui::counter(look, Tone::Muted, changed.len().to_string()))
        .on_press(act(FilesMsg::ToggleChangesSection))]
    .spacing(ui::tokens::SP1);
    if state.changes_section_open {
        for file in &changed {
            rows += 1;
            let open = FilesMsg::ScmSelect(file.path.clone());
            content = content.push(flat_row(state, look, &file.path, "", open));
        }
    }
    content = content.push(
        ui::list_row(look, "Open in sessions")
            .lead(chevron(look, state.open_sessions_section_open))
            .compact()
            .trailing(ui::counter(
                look,
                Tone::Muted,
                state.open_session_files.len().to_string(),
            ))
            .on_press(act(FilesMsg::ToggleOpenSessionsSection)),
    );
    if state.open_sessions_section_open {
        if state.open_sessions_loading {
            content = content.push(ui::loading(look, "Looking at your sessions…"));
        } else if let Some(error) = &state.open_sessions_error {
            content = content.push(ui::callout(
                look,
                ui::Severity::Error,
                error.clone(),
                Some(
                    ui::btn(look, Kind::Ghost, "Retry")
                        .on_press(act(FilesMsg::OpenSessionsRefresh))
                        .into(),
                ),
            ));
        } else if state.open_session_files.is_empty() {
            content = content.push(ui::empty_line(
                look,
                "No open session has edited a file yet.",
            ));
        } else {
            for file in &state.open_session_files {
                rows += 1;
                let who = file.sessions.join(", ");
                let open = FilesMsg::OpenPinned(file.path.clone());
                content = content.push(flat_row(state, look, &file.path, &who, open));
            }
        }
    }
    if rows > LOWER_ROWS {
        container(ui::scroll(look, content))
            .height(Length::Fixed(LOWER_HEIGHT))
            .into()
    } else {
        content.into()
    }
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
