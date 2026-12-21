//! The Files layout's explorer tree, its actions, and find-in-files results.

use crate::app::Msg;
use crate::files_tree::{is_folder, TreeRow};
use crate::files_ui::{FilesMsg, FilesState, SearchOption};
use crate::theme::Palette;
use crate::ui::{self, Kind, Lead, Look, Tone};
use dawsha_files::EntryKind;
use iced::widget::{column, row};
use iced::{Element, Length};

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

fn actions(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let selected = state.selected.clone();
    let folder = selected.as_deref().is_some_and(|path| {
        state
            .listing
            .as_ref()
            .is_some_and(|listing| is_folder(&listing.files, &listing.ignored, path))
    });
    let action_button =
        |label, message: Option<Msg>| ui::btn(look, Kind::Default, label).on_press_maybe(message);
    row![
        action_button("New file", Some(act(FilesMsg::AskNew(EntryKind::File)))),
        action_button("New folder", Some(act(FilesMsg::AskNew(EntryKind::Folder)))),
        action_button(
            "Rename",
            selected.clone().map(|path| act(FilesMsg::AskRename(path)))
        ),
        action_button(
            "Move",
            selected.clone().map(|path| act(FilesMsg::AskMove(path)))
        ),
        action_button(
            "Delete",
            selected.map(|path| act(FilesMsg::AskDelete(
                path,
                if folder {
                    EntryKind::Folder
                } else {
                    EntryKind::File
                }
            )))
        ),
        ui::chip(
            look,
            if state.show_ignored {
                Tone::Accent
            } else {
                Tone::Muted
            },
            "Show ignored"
        )
        .on_press(act(FilesMsg::ToggleIgnored)),
        action_button("Refresh", Some(act(FilesMsg::Refresh))),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .into()
}

fn tree_row(row_data: &TreeRow, selected: bool, look: &Look) -> Element<'static, Msg> {
    let message = if row_data.folder {
        act(FilesMsg::ToggleFolder(row_data.path.clone()))
    } else {
        act(FilesMsg::Open(row_data.path.clone(), None))
    };
    let indent = "  ".repeat(row_data.depth);
    let lead = if row_data.folder {
        ui::icons::FOLDER
    } else {
        ui::icons::FILE
    };
    ui::list_row(look, format!("{indent}{}", row_data.name))
        .lead(Lead::Icon(lead))
        .light()
        .selected(selected)
        .on_press(message)
        .into()
}

fn tree(state: &FilesState, look: &Look) -> Element<'static, Msg> {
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
    let rows = state.tree_rows();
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
    let items = rows
        .iter()
        .map(|row_data| tree_row(row_data, selected == Some(row_data.path.as_str()), look));
    ui::scroll(
        look,
        column(items).spacing(ui::tokens::SP1).width(Length::Fill),
    )
}

/// The explorer: actions for the selected entry above the project tree.
pub(super) fn explorer(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut content = column![actions(state, &look)]
        .spacing(ui::tokens::SP3)
        .height(Length::Fill);
    if let Some(notice) = &state.notice {
        content = content.push(ui::callout(
            &look,
            ui::Severity::Info,
            notice.clone(),
            Some(
                ui::btn(&look, Kind::Ghost, "Dismiss")
                    .on_press(act(FilesMsg::DismissNotice))
                    .into(),
            ),
        ));
    }
    content.push(tree(state, &look)).into()
}

fn search_toggle(
    label: &'static str,
    on: bool,
    option: SearchOption,
    look: &Look,
) -> Element<'static, Msg> {
    ui::chip(look, if on { Tone::Accent } else { Tone::Muted }, label)
        .on_press(act(FilesMsg::SearchToggle(option)))
        .into()
}

/// The Files search form.
pub(super) fn search_box(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let form = &state.search;
    column![
        ui::field(&look, "Search in files", &form.query)
            .search()
            .on_input(|value| act(FilesMsg::SearchText(value)))
            .on_submit(act(FilesMsg::SearchSubmit)),
        row![
            search_toggle("Aa", form.match_case, SearchOption::MatchCase, &look),
            search_toggle("ab", form.whole_word, SearchOption::WholeWord, &look),
            search_toggle(".*", form.regex, SearchOption::Regex, &look),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        ui::field(&look, "Files to include, e.g. *.ts, src/**", &form.include)
            .on_input(|value| act(FilesMsg::SearchIncludeText(value)))
            .on_submit(act(FilesMsg::SearchSubmit)),
    ]
    .spacing(ui::tokens::SP3)
    .into()
}

fn search_summary(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    if state.searching {
        return ui::loading(look, "Searching…");
    }
    if let Some(error) = &state.search_error {
        return ui::tc(look, ui::Role::Secondary, ui::Ink::Danger, error.clone()).into();
    }
    match &state.results {
        Some(found) => ui::t(
            look,
            ui::Role::Secondary,
            crate::files_ui::search_summary(found),
        )
        .into(),
        None => ui::t(
            look,
            ui::Role::Secondary,
            "Search the files of this project. Ignored files are skipped.",
        )
        .into(),
    }
}

/// The search pane with grouped file results and line previews.
pub(super) fn search(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body =
        column![search_box(state, p), search_summary(state, &look)].spacing(ui::tokens::SP3);
    if let Some(found) = &state.results {
        for file in &found.files {
            body = body.push(ui::group_header(&look, file.path.clone(), Vec::new()));
            for item in &file.matches {
                body = body.push(
                    ui::list_row(&look, item.text.clone())
                        .light()
                        .meta(item.line.to_string())
                        .on_press(act(FilesMsg::Open(file.path.clone(), Some(item.line)))),
                );
            }
        }
    }
    ui::scroll(&look, body)
}
