//! The Files layout's explorer: project and branch pickers, the tree and the changed and open files.

use crate::app::{App, Msg};
use crate::files_shell::ShellMsg;
use crate::files_ui::{ExplorerList, FilesMsg, FilesState, LocationMenu};
use crate::theme::Palette;
use crate::ui::rows_window::RowsWindow;
use crate::ui::{self, Kind, Lead, Look, Tone};
use iced::widget::{column, container, row};
use iced::{Element, Length};

#[path = "files_explorer_sections.rs"]
mod files_explorer_sections;
#[path = "files_explorer_tree.rs"]
mod files_explorer_tree;

use self::files_explorer_tree::{actions, flat_row, tree};

/// More rows than this in the two lower sections scroll on their own.
/// The height of what stands above the two lower sections.
const LOWER_REST: f32 = 280.0;
const LOWER_MIN: f32 = 84.0;
const LOWER_MAX: f32 = 200.0;
/// A file row and the gap under it.
const LOWER_STEP: f32 = 32.0;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// The explorer column.
pub(super) fn explorer(app: &App, p: Palette) -> Element<'_, Msg> {
    iced::widget::responsive(move |size| column_of(app, p, size.height)).into()
}

fn column_of(app: &App, p: Palette, height: f32) -> Element<'_, Msg> {
    let state = &app.files;
    let look = Look::new(p);
    let project_open = state.project_section_open.unwrap_or(true);
    let project_name = project_name(state);
    let mut content = loc_head(app, &look).height(Length::Fill);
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
    if project_open && state.folder.is_some() {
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
    let room = ((height - LOWER_REST) * 0.3).clamp(LOWER_MIN, LOWER_MAX);
    let cap = (room / LOWER_STEP).floor() * LOWER_STEP;
    content = content.push(lower(state, &look, cap));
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

/// The project and branch pickers above the column, shared with Source control. Each opens its menu under itself.
pub(super) fn loc_head<'a>(app: &App, look: &Look) -> iced::widget::Column<'a, Msg> {
    let state = &app.files;
    let hung = |row: Element<'a, Msg>, menu: LocationMenu| {
        let open = (state.location_menu == Some(menu))
            .then(|| super::files_menus::location(app, look, menu));
        ui::anchored_start(row, open, act(FilesMsg::MenusClose))
    };
    let entries = &state.workspaces.entries;
    let open = entries.iter().find(|entry| state.is_folder(&entry.folder));
    let linked = open.filter(|entry| !entry.main);
    // A worktree's row keeps the project's name; the branch row says which checkout is open.
    let project = linked
        .and(entries.iter().find(|entry| entry.main))
        .map_or_else(|| project_name(state), |main| folder_name(&main.folder));
    let row = picker(
        look,
        ui::icons::FOLDER,
        project,
        None,
        LocationMenu::Project,
    );
    let mut content = column![hung(row, LocationMenu::Project)].spacing(ui::tokens::SP1);
    if state.listing.as_ref().is_some_and(|listing| listing.repo) {
        let branch = state
            .scm
            .status
            .as_ref()
            .and_then(|status| status.info.branch.clone())
            .or_else(|| {
                open.filter(|entry| entry.detached).map(|entry| {
                    format!(
                        "detached {}",
                        entry.head.chars().take(7).collect::<String>()
                    )
                })
            });
        if let Some(branch) = branch {
            let row = picker(
                look,
                ui::icons::BRANCH,
                branch,
                linked.map(|entry| entry.folder.clone()),
                LocationMenu::Branch,
            );
            content = content.push(hung(row, LocationMenu::Branch));
        }
    }
    content
}

/// The last part of a path.
pub(super) fn folder_name(folder: &str) -> String {
    folder
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(folder)
        .to_string()
}

fn picker<'a>(
    look: &Look,
    icon: ui::icons::Icon,
    label: String,
    worktree: Option<String>,
    menu: LocationMenu,
) -> Element<'a, Msg> {
    let chevron = ui::icon_ink(look, ui::icons::CHEVRON_DOWN, 14.0, ui::Ink::Text3);
    let trailing: Element<'a, Msg> = match &worktree {
        Some(_) => row![
            Element::from(ui::chip(look, Tone::Accent, "worktree")),
            chevron
        ]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center)
        .into(),
        None => chevron,
    };
    let row: Element<'a, Msg> = ui::list_row(look, label)
        .lead(Lead::Icon(icon))
        .trailing(trailing)
        .light()
        .compact()
        .on_press(act(FilesMsg::LocationToggle(menu)))
        .into();
    match worktree {
        Some(folder) => ui::tip_on(look, row, folder),
        None => row,
    }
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

/// A list of `total` file rows no taller than `cap`, building only the rows in view.
fn boxed(
    look: &Look,
    total: usize,
    cap: f32,
    list: ExplorerList,
    state: &FilesState,
    row_at: impl Fn(usize) -> Element<'static, Msg>,
) -> Element<'static, Msg> {
    let tall = (total as f32 * LOWER_STEP).min(cap) - ui::tokens::SP1;
    let at = match list {
        ExplorerList::Tree => state.lists_at.tree,
        ExplorerList::Changes => state.lists_at.changes,
        ExplorerList::Sessions => state.lists_at.sessions,
    };
    let window = files_explorer_tree::in_view(total, LOWER_STEP, at, tall);
    let mut rows = RowsWindow::default();
    let mut gap = window.start as f32 * LOWER_STEP;
    for at in window.clone() {
        rows.push(at as u64, gap, row_at(at));
        gap = ui::tokens::SP1;
    }
    let tail = (total - window.end) as f32 * LOWER_STEP;
    let scrolled = move |view: iced::widget::scrollable::Viewport| {
        let at = view.absolute_offset().y;
        act(FilesMsg::Shell(ShellMsg::ListScrolled(list, at)))
    };
    container(ui::scroll_watched(look, rows.tail(tail), scrolled))
        .height(Length::Fixed(tall))
        .into()
}

/// The Changes and Open in sessions sections, at the foot of the column.
fn lower(state: &FilesState, look: &Look, cap: f32) -> Element<'static, Msg> {
    let changed = state.scm.status.as_ref().map_or_else(Vec::new, |status| {
        status
            .info
            .files
            .iter()
            .filter(|file| file.index != '.' || file.worktree != '.' || file.untracked)
            .collect()
    });
    let section = |title: &str, open: bool, count: usize, toggle: FilesMsg| {
        ui::list_row(look, title)
            .lead(chevron(look, open))
            .compact()
            .trailing(ui::counter(look, Tone::Muted, count.to_string()))
            .on_press(act(toggle))
    };
    let mut content = column![section(
        "Changes",
        state.changes_section_open,
        changed.len(),
        FilesMsg::ToggleChangesSection,
    )]
    .spacing(ui::tokens::SP1);
    if state.changes_section_open && !changed.is_empty() {
        let rows = boxed(
            look,
            changed.len(),
            cap,
            ExplorerList::Changes,
            state,
            |at| {
                let file = changed[at];
                let open = FilesMsg::ScmSelect(file.path.clone());
                flat_row(state, look, &file.path, "", open)
            },
        );
        content = content.push(rows);
    }
    content = content.push(section(
        "Open in sessions",
        state.open_sessions_section_open,
        state.open_session_files.len(),
        FilesMsg::ToggleOpenSessionsSection,
    ));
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
            let total = state.open_session_files.len();
            let rows = boxed(look, total, cap, ExplorerList::Sessions, state, |at| {
                let file = &state.open_session_files[at];
                let who = file.sessions.join(", ");
                let open = FilesMsg::OpenPinned(file.path.clone());
                flat_row(state, look, &file.path, &who, open)
            });
            content = content.push(rows);
        }
    }
    content.into()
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
