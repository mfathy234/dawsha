//! The panel's list: one row per changed file, big folders of new files folded into one.

use super::{files_scm_dialogs, scm};
use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState, ScmMenu, ScmUi};
use crate::ui::{self, IconSize, Ink, Look, Role};
use dawsha_git::GitFileEntry;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

/// A folder of new files folds into one row from this size or file count up.
const FOLD_BYTES: u64 = 5 * 1024 * 1024;
const FOLD_FILES: usize = 25;
/// The folder's size is shown as a warning from here.
const HEAVY_BYTES: u64 = 100 * 1024 * 1024;

/// The letter at a row's end and its colour: new and added files share the A, as in the released app.
pub(in crate::view) fn letter(file: &GitFileEntry) -> (char, Ink) {
    let code = crate::files_ui::letter_code(file);
    (code, letter_ink(code))
}

/// The colour of a row's letter.
pub(super) fn letter_ink(code: char) -> Ink {
    match code {
        'M' => Ink::Needs,
        'A' => Ink::Accent,
        'D' | '!' => Ink::Danger,
        _ => Ink::Text3,
    }
}

/// Lines added and removed, each in its colour; nothing for a binary or unread file.
pub(super) fn counts<'a>(look: &Look, file: &GitFileEntry) -> Option<Element<'a, Msg>> {
    if file.added.is_none() && file.removed.is_none() {
        return None;
    }
    Some(counts_of(
        look,
        file.added.unwrap_or(0),
        file.removed.unwrap_or(0),
    ))
}

/// "+added -removed", each in its colour.
pub(in crate::view) fn counts_of<'a>(look: &Look, added: u64, removed: u64) -> Element<'a, Msg> {
    row![
        ui::tc(look, Role::Caption, Ink::Accent, format!("+{added}")),
        ui::tc(
            look,
            Role::Caption,
            Ink::Danger,
            format!("\u{2212}{removed}")
        ),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

/// The changed files, with big folders of new files folded into one row each.
pub(super) fn rows<'a>(
    state: &'a FilesState,
    look: &Look,
    files: &'a [GitFileEntry],
    narrow: bool,
) -> Element<'a, Msg> {
    let scm_state = &state.scm;
    let folded: Vec<_> = scm_state
        .untracked_folders
        .iter()
        .filter(|f| f.capped || f.bytes >= FOLD_BYTES || f.files >= FOLD_FILES)
        .collect();
    let mut placed: Vec<&str> = Vec::new();
    let mut list = column![].spacing(2);
    for file in files {
        let folder = folded
            .iter()
            .find(|f| file.untracked && file.path.starts_with(&f.path));
        let Some(folder) = folder else {
            list = list.push(file_row(state, look, file, 0.0, narrow));
            continue;
        };
        if placed.contains(&folder.path.as_str()) {
            continue;
        }
        placed.push(&folder.path);
        let open = scm_state.panel.open_folders.contains(&folder.path);
        list = list.push(folder_row(look, narrow, folder, open));
        if open {
            for child in files
                .iter()
                .filter(|child| child.untracked && child.path.starts_with(&folder.path))
            {
                list = list.push(file_row(state, look, child, 16.0, narrow));
            }
        }
    }
    list.into()
}

fn folder_row<'a>(
    look: &Look,
    narrow: bool,
    folder: &crate::app::files::git_extras::UntrackedFolder,
    open: bool,
) -> Element<'a, Msg> {
    let bytes = format!(
        "{}{}",
        if folder.capped { "over " } else { "" },
        files_scm_dialogs::format_size(folder.bytes)
    );
    // A narrow column keeps the folder's name and drops the file count.
    let size = if narrow {
        bytes
    } else {
        format!(
            "{}{} new {} \u{00b7} {bytes}",
            folder.files,
            if folder.capped { "+" } else { "" },
            if folder.files == 1 && !folder.capped {
                "file"
            } else {
                "files"
            },
        )
    };
    let ink = if folder.bytes >= HEAVY_BYTES {
        Ink::Needs
    } else {
        Ink::Text3
    };
    let chevron = if open {
        ui::icons::CHEVRON_DOWN
    } else {
        ui::icons::CHEVRON_RIGHT
    };
    let lead = row![
        ui::icon_ink(look, chevron, 14.0, Ink::Text3),
        ui::folder_mark(look, open),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center);
    row![
        ui::file_row(
            look,
            ui::FileRow {
                lead: lead.into(),
                name: folder.path.clone(),
                folder: String::new(),
                trailing: Some(ui::line(look, Role::Caption, ink, size).into()),
                selected: false,
                on_press: scm(ScmUi::Folder(folder.path.clone())),
                on_right_press: Some(scm(ScmUi::Menu(ScmMenu::Folder(folder.path.clone())))),
            },
        ),
        ui::icon_btn(
            look,
            ui::icons::MORE,
            "Folder actions",
            IconSize::Sm,
            false,
            Some(scm(ScmUi::Menu(ScmMenu::Folder(folder.path.clone())))),
        ),
    ]
    .spacing(2)
    .align_y(iced::Alignment::Center)
    .into()
}

fn file_row<'a>(
    state: &'a FilesState,
    look: &Look,
    file: &'a GitFileEntry,
    indent: f32,
    narrow: bool,
) -> Element<'a, Msg> {
    let panel = &state.scm.panel;
    let path = file.path.clone();
    let viewed = panel.viewed.contains(&file.path);
    let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
    let ticked = path.clone();
    let lead = row![
        Space::new().width(Length::Fixed(indent)),
        ui::check(look, "", viewed, move |on| scm(ScmUi::Viewed(
            ticked.clone(),
            on
        ))),
        ui::file_mark(look, &file.path),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center);
    let (code, ink) = letter(file);
    let mut trailing = row![]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    let overlapped = panel
        .touches
        .as_ref()
        .is_some_and(|touches| touches.overlapped.contains(&file.path));
    if overlapped {
        trailing = trailing.push(ui::tip_on(
            look,
            ui::tc(look, Role::Caption, Ink::Text3, "Also edited"),
            "Another session in this checkout also changed this file",
        ));
    }
    // A narrow column keeps the name readable: the warning outranks the line counts.
    if let Some(counts) = counts(look, file).filter(|_| !(narrow && overlapped)) {
        trailing = trailing.push(counts);
    }
    trailing = trailing.push(
        container(ui::tc(look, Role::MonoSm, ink, code.to_string())).center_x(Length::Fixed(14.0)),
    );
    let press = if file.conflicted {
        Msg::Files(FilesMsg::ScmOpenConflict(path.clone()))
    } else {
        scm(ScmUi::Open(path.clone()))
    };
    ui::file_row(
        look,
        ui::FileRow {
            lead: lead.into(),
            name: name.to_string(),
            folder: folder.to_string(),
            trailing: Some(trailing.into()),
            selected: state.scm.selected.as_deref() == Some(file.path.as_str()),
            on_press: press,
            on_right_press: Some(scm(ScmUi::Menu(ScmMenu::More(Some(path))))),
        },
    )
}
