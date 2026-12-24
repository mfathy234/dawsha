//! Project tree rows, the section's actions and the flat rows of changed and open files.

use crate::app::Msg;
use crate::files_shell::ShellMsg;
use crate::files_ui::{Dialog, ExplorerList, FilesMsg, FilesState, GitMarks};
use crate::ui::rows_window::RowsWindow;
use crate::ui::{self, files_icons, FileRow, Ink, Look, Role};
use dawsha_files::EntryKind;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const INDENT: f32 = 14.0;
/// The height of a file or folder row.
const ROW: f32 = 28.0;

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
    let letter = state.git_marks().letter(path);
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
            trailing: letter.map(|found| badge(look, found)),
            selected: state.active_path() == Some(path),
            on_press: act(message),
            on_right_press: Some(act(FilesMsg::RowMenu(path.to_string(), false))),
        },
    )
}

/// The rows built above and below the ones in view.
const MARGIN: usize = 10;

/// The rows of a list `total` long with `step` pixels each that are built, for a view `height` tall
/// scrolled to `at`.
pub(super) fn in_view(total: usize, step: f32, at: f32, height: f32) -> std::ops::Range<usize> {
    let at = at.min((total as f32 * step - height).max(0.0)).max(0.0);
    let start = ((at / step) as usize).saturating_sub(MARGIN);
    let end = ((at + height) / step).ceil() as usize + MARGIN;
    start.min(total)..end.min(total)
}

/// Draws the project tree or its loading and empty state.
pub(super) fn tree<'a>(state: &'a FilesState, look: &Look) -> Element<'a, Msg> {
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
    if state.listing.is_none() {
        return ui::loading(look, "Loading files…");
    }
    let look = *look;
    iced::widget::responsive(move |size| rows(state, &look, size.height)).into()
}

/// The key of a row that is not a file or folder of the listing.
fn own_key(which: u8) -> u64 {
    u64::MAX - u64::from(which)
}

fn path_key(path: &str) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(path, &mut hasher);
    std::hash::Hasher::finish(&hasher)
}

/// The tree's rows: those in view, and wherever they are the ones being named or carried.
fn rows<'a>(state: &'a FilesState, look: &Look, height: f32) -> Element<'a, Msg> {
    let filter = state.file_filter.trim().to_lowercase();
    let (Some(listing), Some((index, shown))) = (&state.listing, state.shown_rows(&filter)) else {
        return ui::loading(look, "Loading files…");
    };
    let mut items = RowsWindow::default();
    if let Some(Dialog::New {
        kind,
        parent,
        name,
        error,
    }) = &state.dialog
    {
        if parent.is_empty() {
            let folder = *kind == EntryKind::Folder;
            items.push(own_key(0), 0.0, name_row(look, 0, folder, name, error));
        }
    }
    let named = match &state.dialog {
        Some(Dialog::Rename { path, .. }) => Some(path),
        Some(Dialog::New { parent, .. }) => Some(parent),
        _ => None,
    };
    let carried = state.shell.drag.as_ref().map(|(path, _)| path);
    let marks = state.git_marks();
    let window = in_view(shown.len(), ROW, state.lists_at.tree, height);
    let mut skipped = 0;
    for (at, flat) in shown.iter().enumerate() {
        if !window.contains(&at) {
            let path = index.row_path(*flat, &listing.files, &listing.ignored);
            if named.is_none_or(|held| held != path) && carried.is_none_or(|held| held != path) {
                skipped += 1;
                continue;
            }
        }
        let row_data = index.row(*flat, &listing.files, &listing.ignored);
        let gap = std::mem::take(&mut skipped) as f32 * ROW;
        let key = path_key(&row_data.path);
        match &state.dialog {
            Some(Dialog::Rename { path, name, error }) if *path == row_data.path => {
                let field = name_row(look, row_data.depth, row_data.folder, name, error);
                items.push(own_key(1), gap, field);
            }
            Some(Dialog::New {
                kind,
                parent,
                name,
                error,
            }) if *parent == row_data.path => {
                let depth = row_data.depth + 1;
                let folder = *kind == EntryKind::Folder;
                items.push(key, gap, tree_row(state, &marks, row_data, look));
                items.push(own_key(2), 0.0, name_row(look, depth, folder, name, error));
            }
            _ => items.push(key, gap, tree_row(state, &marks, row_data, look)),
        }
    }
    let mut gap = skipped as f32 * ROW;
    if listing.truncated {
        let said = "Showing the first files only. Use Go to file to find the rest.".to_string();
        items.push(own_key(3), std::mem::take(&mut gap), footnote(look, said));
    }
    if state.show_ignored && listing.ignored_more > 0 {
        let said = format!("{} more ignored files are not shown.", listing.ignored_more);
        items.push(own_key(4), std::mem::take(&mut gap), footnote(look, said));
    }
    if items.is_empty() && shown.is_empty() {
        return ui::empty_line(
            look,
            if listing.files.is_empty() {
                "This project has no files."
            } else {
                "No files match."
            },
        );
    }
    let list = ui::scroll_watched(look, items.tail(gap), |view| {
        let at = view.absolute_offset().y;
        act(FilesMsg::Shell(ShellMsg::ListScrolled(
            ExplorerList::Tree,
            at,
        )))
    });
    // Leaving the tree lets go of the folder a carried row would land in.
    iced::widget::mouse_area(list)
        .on_exit(act(FilesMsg::Shell(ShellMsg::TreeHover(None))))
        .into()
}

fn tree_row(
    state: &FilesState,
    marks: &GitMarks,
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
        marks
            .changed_in(&path)
            .map(|count| ui::tc(look, Role::Caption, Ink::Text3, count.to_string()).into())
    } else {
        marks.letter(&path).map(|found| badge(look, found))
    };
    let message = FilesMsg::Shell(ShellMsg::TreePress(path.clone(), row_data.folder));
    let into = if row_data.folder {
        path.clone()
    } else {
        dawsha_files::parent_of(&path).to_string()
    };
    let shell = &state.shell;
    let dragging = shell.drag.is_some();
    let selected = state.selected.as_deref() == Some(path.as_str())
        || shell.marked.contains(&path)
        || (dragging && row_data.folder && shell.drop_into.as_deref() == Some(path.as_str()));
    let row = ui::file_row(
        look,
        FileRow {
            lead,
            name: row_data.name,
            folder: String::new(),
            trailing,
            selected,
            on_press: act(message),
            on_right_press: Some(act(FilesMsg::RowMenu(path.clone(), row_data.folder))),
        },
    );
    let row = ui::drag::drag(row)
        .source(
            act(FilesMsg::Shell(ShellMsg::TreeDrag(path))),
            act(FilesMsg::DragEnd),
        )
        .through(0.0);
    iced::widget::mouse_area(row)
        .on_enter(act(FilesMsg::Shell(ShellMsg::TreeHover(Some(into)))))
        .into()
}

fn footnote(look: &Look, said: String) -> Element<'static, Msg> {
    iced::widget::container(ui::tc(look, Role::Caption, Ink::Text3, said))
        .padding([ui::tokens::SP2, ui::tokens::SP3])
        .into()
}

pub(crate) fn name_field_id() -> iced::widget::Id {
    iced::widget::Id::new("files-tree-name")
}

/// The box a new or renamed entry is typed into, in its place in the tree.
fn name_row(
    look: &Look,
    depth: usize,
    folder: bool,
    name: &str,
    error: &Option<String>,
) -> Element<'static, Msg> {
    let field = ui::field(look, if folder { "Folder name" } else { "File name" }, name)
        .id(name_field_id())
        .on_input(|value| act(FilesMsg::DialogText(value)))
        .on_submit(act(FilesMsg::DialogConfirm));
    let indent = depth as f32 * INDENT + 18.0;
    let mut body = column![row![
        Space::new().width(Length::Fixed(indent)),
        ui::on_escape(field, act(FilesMsg::DialogCancel)),
    ]];
    if let Some(error) = error {
        body = body.push(
            iced::widget::container(ui::tc(look, Role::Caption, Ink::Danger, error.clone()))
                .padding(
                    iced::Padding::ZERO
                        .left(indent + ui::tokens::SP2)
                        .bottom(ui::tokens::SP1),
                ),
        );
    }
    body.into()
}
