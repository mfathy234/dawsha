//! Project tree rows, the section's actions and the flat rows of changed and open files.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::ui::{self, files_icons, FileRow, Ink, Look, Role};
use dawsha_files::EntryKind;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const INDENT: f32 = 14.0;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// The project section's actions, at its right end.
pub(super) fn actions(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let icon = |icon, tip, on, message: FilesMsg| {
        ui::icon_btn(look, icon, tip, ui::IconSize::Sm, on, Some(act(message)))
    };
    row![
        Space::new().width(Length::Fill),
        icon(
            files_icons::NEW_FILE,
            "New file",
            false,
            FilesMsg::AskNew(EntryKind::File),
        ),
        icon(
            files_icons::NEW_FOLDER,
            "New folder",
            false,
            FilesMsg::AskNew(EntryKind::Folder),
        ),
        icon(files_icons::RELOAD, "Refresh", false, FilesMsg::Refresh),
        icon(
            files_icons::FOLD_ALL,
            "Collapse all folders",
            false,
            FilesMsg::CollapseFolders,
        ),
        icon(
            files_icons::EYE,
            "Show ignored files",
            state.show_ignored,
            FilesMsg::ToggleIgnored,
        ),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

/// The Git letter of a changed file, if it has one.
fn letter(state: &FilesState, path: &str) -> Option<&'static str> {
    let status = state.scm.status.as_ref()?;
    let file = status.info.files.iter().find(|file| file.path == path)?;
    let either = |code| file.index == code || file.worktree == code;
    Some(if file.conflicted {
        "!"
    } else if file.untracked || either('A') {
        "A"
    } else if either('D') {
        "D"
    } else if either('R') {
        "R"
    } else if either('M') {
        "M"
    } else {
        return None;
    })
}

fn badge(look: &Look, letter: &'static str) -> Element<'static, Msg> {
    let ink = match letter {
        "M" => Ink::Needs,
        "A" => Ink::Accent,
        "D" | "!" => Ink::Danger,
        _ => Ink::Text3,
    };
    ui::tc(look, Role::Caption, ink, letter).into()
}

/// A row of the Changes and Open in sessions sections: mark, name, folder and Git letter.
pub(super) fn flat_row(
    state: &FilesState,
    look: &Look,
    path: &str,
    who: &str,
    message: FilesMsg,
) -> Element<'static, Msg> {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let folder = [folder, who]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    ui::file_row(
        look,
        FileRow {
            lead: ui::file_mark(look, path),
            name: name.to_string(),
            folder,
            trailing: letter(state, path).map(|found| badge(look, found)),
            selected: state.active_path() == Some(path),
            on_press: act(message),
            on_right_press: Some(act(FilesMsg::RowMenu(path.to_string(), false))),
        },
    )
}

/// Draws the project tree or its loading and empty state.
pub(super) fn tree(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    if state.folder.is_none() {
        return ui::empty_line(look, "Choose a folder first.");
    }
    if let Some(error) = &state.error {
        return ui::error_block(
            look,
            "Files could not be loaded",
            error.clone(),
            None,
            Vec::new(),
        );
    }
    let Some(listing) = &state.listing else {
        return ui::loading(look, "Loading files…");
    };
    let filter = state.file_filter.trim().to_lowercase();
    let items = state
        .tree_rows()
        .into_iter()
        .filter(|row| {
            filter.is_empty()
                || row.name.to_lowercase().contains(&filter)
                || row.path.to_lowercase().contains(&filter)
        })
        .map(|row_data| tree_row(state, row_data, look))
        .collect::<Vec<_>>();
    if items.is_empty() {
        return ui::empty_line(
            look,
            if listing.files.is_empty() {
                "This project has no files."
            } else {
                "No files match."
            },
        );
    }
    ui::scroll(look, column(items).width(Length::Fill))
}

fn tree_row(
    state: &FilesState,
    row_data: crate::files_tree::TreeRow,
    look: &Look,
) -> Element<'static, Msg> {
    let path = row_data.path;
    let chevron: Element<'static, Msg> = if row_data.folder {
        ui::icon_ink(
            look,
            if row_data.open {
                ui::icons::CHEVRON_DOWN
            } else {
                ui::icons::CHEVRON_RIGHT
            },
            12.0,
            Ink::Text3,
        )
    } else {
        Space::new().into()
    };
    let mark = if row_data.folder {
        ui::folder_mark(look, row_data.open)
    } else {
        ui::file_mark(look, &path)
    };
    let lead = row![
        Space::new().width(Length::Fixed(row_data.depth as f32 * INDENT)),
        iced::widget::container(chevron).center_x(Length::Fixed(14.0)),
        mark,
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center)
    .into();
    let trailing = if row_data.folder {
        changed_in(state, &path)
            .map(|count| ui::tc(look, Role::Caption, Ink::Text3, count.to_string()).into())
    } else {
        letter(state, &path).map(|found| badge(look, found))
    };
    let message = if row_data.folder {
        FilesMsg::ToggleFolder(path.clone())
    } else {
        FilesMsg::OpenPreview(path.clone())
    };
    ui::file_row(
        look,
        FileRow {
            lead,
            name: row_data.name,
            folder: String::new(),
            trailing,
            selected: state.selected.as_deref() == Some(path.as_str()),
            on_press: act(message),
            on_right_press: Some(act(FilesMsg::RowMenu(path, row_data.folder))),
        },
    )
}

/// How many files under `folder` have changes.
fn changed_in(state: &FilesState, folder: &str) -> Option<usize> {
    let count = state
        .scm
        .status
        .as_ref()?
        .info
        .files
        .iter()
        .filter(|file| {
            file.path
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .count();
    (count > 0).then_some(count)
}
