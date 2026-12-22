//! Project tree rows and their actions.

use crate::app::Msg;
use crate::files_tree::{is_folder, TreeRow};
use crate::files_ui::{FilesMsg, FilesState};
use crate::ui::{self, Kind, Lead, Look, Role, Tone};
use dawsha_files::EntryKind;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// Draws tree actions and any selected entry actions.
pub(super) fn actions(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let selected = state.selected.clone();
    let folder = selected.as_deref().is_some_and(|path| {
        state
            .listing
            .as_ref()
            .is_some_and(|listing| is_folder(&listing.files, &listing.ignored, path))
    });
    let icon = |icon, tip, on, message: Msg| {
        ui::icon_btn(look, icon, tip, ui::IconSize::Sm, on, Some(message))
    };
    let head = row![
        icon(
            ui::icons::PLUS,
            "New file",
            false,
            act(FilesMsg::AskNew(EntryKind::File)),
        ),
        icon(
            ui::icons::FOLDER,
            "New folder",
            false,
            act(FilesMsg::AskNew(EntryKind::Folder)),
        ),
        icon(
            ui::icons::DIM,
            "Show ignored",
            state.show_ignored,
            act(FilesMsg::ToggleIgnored),
        ),
        icon(ui::icons::REFRESH, "Refresh", false, act(FilesMsg::Refresh)),
        icon(
            ui::icons::COLLAPSE,
            "Collapse all folders",
            false,
            act(FilesMsg::CollapseFolders),
        ),
    ]
    .spacing(ui::tokens::SP1)
    .wrap();
    let Some(path) = selected else {
        return head.into();
    };
    let kind = if folder {
        EntryKind::Folder
    } else {
        EntryKind::File
    };
    let picked = row![
        ui::btn(look, Kind::Default, "Open").on_press(act(FilesMsg::FileAction(
            crate::file_actions::FileAction::OpenDefault,
            Some(path.clone())
        ))),
        ui::btn(look, Kind::Ghost, "Open in VS Code").on_press(act(FilesMsg::FileAction(
            crate::file_actions::FileAction::OpenVsCode {
                line: None,
                column: None
            },
            Some(path.clone())
        ))),
        ui::btn(look, Kind::Ghost, "Open in browser").on_press(act(FilesMsg::FileAction(
            crate::file_actions::FileAction::OpenBrowser,
            Some(path.clone())
        ))),
        ui::btn(look, Kind::Ghost, "Reveal").on_press(act(FilesMsg::FileAction(
            crate::file_actions::FileAction::Reveal,
            Some(path.clone())
        ))),
        ui::btn(look, Kind::Ghost, "Rename").on_press(act(FilesMsg::AskRename(path.clone()))),
        ui::btn(look, Kind::Ghost, "Move").on_press(act(FilesMsg::AskMove(path.clone()))),
        ui::btn(look, Kind::DangerQuiet, "Delete").on_press(act(FilesMsg::AskDelete(path, kind))),
    ]
    .spacing(ui::tokens::SP1)
    .wrap();
    row![head, picked].spacing(ui::tokens::SP1).wrap().into()
}

fn tree_row(
    state: &FilesState,
    row_data: &TreeRow,
    selected: bool,
    look: &Look,
) -> Element<'static, Msg> {
    let message = if row_data.folder {
        act(FilesMsg::ToggleFolder(row_data.path.clone()))
    } else {
        act(FilesMsg::Open(row_data.path.clone(), None))
    };
    let indent = "  ".repeat(row_data.depth);
    let lead = if row_data.folder {
        row![
            ui::icon_ink(
                look,
                if row_data.open {
                    ui::icons::CHEVRON_DOWN
                } else {
                    ui::icons::CHEVRON_RIGHT
                },
                12.0,
                ui::Ink::Text3,
            ),
            ui::icon_ink(look, ui::icons::FOLDER, 14.0, ui::Ink::Text2),
        ]
        .spacing(ui::tokens::SP1)
        .into()
    } else {
        row![
            Space::new().width(Length::Fixed(12.0)),
            ui::t(look, Role::Caption, file_mark(&row_data.name)),
        ]
        .spacing(ui::tokens::SP1)
        .into()
    };
    let mut view = ui::list_row(look, format!("{indent}{}", row_data.name))
        .lead(Lead::Element(lead))
        .compact()
        .light()
        .selected(selected)
        .on_press(message);
    let change = state.scm.status.as_ref().and_then(|status| {
        status
            .info
            .files
            .iter()
            .find(|file| file.path == row_data.path)
            .map(|file| {
                if file.conflicted {
                    "!"
                } else if file.untracked {
                    "U"
                } else if file.worktree == 'A' || file.index == 'A' {
                    "A"
                } else if file.worktree != '.' || file.index != '.' {
                    "M"
                } else {
                    ""
                }
            })
    });
    if let Some(change) = change.filter(|change| !change.is_empty()) {
        view = view.trailing(ui::chip(look, Tone::Needs, change));
    }
    view.into()
}

fn file_mark(name: &str) -> &'static str {
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if extension.eq_ignore_ascii_case("ts") || extension.eq_ignore_ascii_case("tsx") {
        "TS"
    } else if extension.eq_ignore_ascii_case("js") || extension.eq_ignore_ascii_case("jsx") {
        "JS"
    } else if extension.eq_ignore_ascii_case("json") {
        "{}"
    } else if extension.eq_ignore_ascii_case("rs") {
        "RS"
    } else if extension.eq_ignore_ascii_case("md") {
        "M"
    } else {
        "•"
    }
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
    let rows = state
        .tree_rows()
        .into_iter()
        .filter(|row| {
            filter.is_empty()
                || row.name.to_lowercase().contains(&filter)
                || row.path.to_lowercase().contains(&filter)
        })
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return ui::empty_line(
            look,
            if listing.files.is_empty() {
                "This project has no files."
            } else {
                "No files match."
            },
        );
    }
    let selected = state.selected.as_deref();
    let items = rows.iter().map(|row_data| {
        tree_row(
            state,
            row_data,
            selected == Some(row_data.path.as_str()),
            look,
        )
    });
    ui::scroll(look, column(items).width(Length::Fill))
}
