//! The Files layout's left column: the explorer tree with its actions, and find in files with its results.

use super::widgets::{control, row_style};
use crate::app::Msg;
use crate::files_tree::{is_folder, TreeRow};
use crate::files_ui::{FilesMsg, FilesState, SearchOption};
use crate::theme::{Palette, RADIUS_CONTROL};
use dawsha_files::EntryKind;
use iced::widget::{button, column, row, scrollable, text, text_input, Column, Space};
use iced::{Background, Border, Element, Length, Padding};

/// How far each folder level indents a row, in pixels.
const INDENT: f32 = 14.0;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

fn note<'a>(message: &'a str, color: iced::Color) -> Element<'a, Msg> {
    text(message).size(12).color(color).into()
}

/// The explorer's action row for the selected entry. The actions that act on a row are off without a selection.
fn actions(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let selected = state.selected.clone();
    let folder = selected.as_deref().is_some_and(|path| {
        state
            .listing
            .as_ref()
            .is_some_and(|listing| is_folder(&listing.files, &listing.ignored, path))
    });
    let chip = |label: &'static str, on: bool, msg: Option<Msg>| {
        button(text(label).size(12))
            .padding(Padding::from([3.0, 7.0]))
            .style(move |_, status| control(p, status, on))
            .on_press_maybe(msg)
    };
    let row_action = |label: &'static str, make: fn(String) -> FilesMsg| {
        chip(label, false, selected.clone().map(|path| act(make(path))))
    };
    let delete = selected.clone().map(|path| {
        act(FilesMsg::AskDelete(
            path,
            if folder {
                EntryKind::Folder
            } else {
                EntryKind::File
            },
        ))
    });
    row![
        chip(
            "New file",
            false,
            Some(act(FilesMsg::AskNew(EntryKind::File)))
        ),
        chip(
            "New folder",
            false,
            Some(act(FilesMsg::AskNew(EntryKind::Folder)))
        ),
        row_action("Rename", FilesMsg::AskRename),
        row_action("Move", FilesMsg::AskMove),
        chip("Delete", false, delete),
        chip(
            "Show ignored",
            state.show_ignored,
            Some(act(FilesMsg::ToggleIgnored))
        ),
        chip("Refresh", false, Some(act(FilesMsg::Refresh))),
    ]
    .spacing(4)
    .wrap()
    .into()
}

fn tree_row(row_data: &TreeRow, selected: bool, p: Palette) -> Element<'static, Msg> {
    let twist = match (row_data.folder, row_data.open) {
        (true, true) => "▾",
        (true, false) => "▸",
        (false, _) => " ",
    };
    let color = if row_data.ignored { p.text3 } else { p.text };
    let message = if row_data.folder {
        act(FilesMsg::ToggleFolder(row_data.path.clone()))
    } else {
        act(FilesMsg::Open(row_data.path.clone(), None))
    };
    let label = row![
        Space::new().width(Length::Fixed(INDENT * row_data.depth as f32)),
        text(twist).size(10).color(p.text3),
        text(row_data.name.clone()).size(12).color(color),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    button(label)
        .width(Length::Fill)
        .padding(Padding::from([2.0, 6.0]))
        .style(move |_, status| row_style(p, status, selected))
        .on_press(message)
        .into()
}

fn tree(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    if state.folder.is_none() {
        return note("Choose a folder first.", p.text2);
    }
    if let Some(error) = &state.error {
        return note(error, p.err);
    }
    let Some(listing) = &state.listing else {
        return note("Loading files…", p.text2);
    };
    let rows = state.tree_rows();
    if rows.is_empty() {
        let message = if listing.files.is_empty() {
            "This project has no files."
        } else {
            "No files match."
        };
        return note(message, p.text2);
    }
    let selected = state.selected.as_deref();
    let items = rows
        .iter()
        .map(|row_data| tree_row(row_data, selected == Some(row_data.path.as_str()), p));
    scrollable(Column::with_children(items).spacing(1).width(Length::Fill))
        .height(Length::Fill)
        .into()
}

/// The explorer: the actions for the selected entry above the tree of the project.
pub(super) fn explorer(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let mut content = column![actions(state, p)].spacing(8).height(Length::Fill);
    if let Some(notice) = &state.notice {
        content = content.push(
            row![
                text(notice.clone()).size(11).color(p.text2),
                button(text("×").size(12).color(p.text3))
                    .padding(Padding::from([2.0, 5.0]))
                    .style(move |_, status| control(p, status, false))
                    .on_press(act(FilesMsg::DismissNotice)),
            ]
            .spacing(4),
        );
    }
    content.push(tree(state, p)).into()
}

fn input_style(p: Palette) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, _| text_input::Style {
        background: Background::Color(p.well),
        border: Border {
            color: p.line2,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        icon: p.text3,
        placeholder: p.text3,
        value: p.text,
        selection: p.selection,
    }
}

fn search_toggle(
    label: &'static str,
    on: bool,
    option: SearchOption,
    p: Palette,
) -> Element<'static, Msg> {
    button(text(label).size(12))
        .padding(Padding::from([3.0, 7.0]))
        .style(move |_, status| control(p, status, on))
        .on_press(act(FilesMsg::SearchToggle(option)))
        .into()
}

pub(super) fn search_box(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let form = &state.search;
    column![
        text_input("Search in files", &form.query)
            .on_input(|text| act(FilesMsg::SearchText(text)))
            .on_submit(act(FilesMsg::SearchSubmit))
            .size(12)
            .padding(Padding::from([5.0, 8.0]))
            .style(input_style(p)),
        row![
            search_toggle("Aa", form.match_case, SearchOption::MatchCase, p),
            search_toggle("ab", form.whole_word, SearchOption::WholeWord, p),
            search_toggle(".*", form.regex, SearchOption::Regex, p),
        ]
        .spacing(6)
        .wrap(),
        text_input("Files to include, e.g. *.ts, src/**", &form.include)
            .on_input(|text| act(FilesMsg::SearchIncludeText(text)))
            .on_submit(act(FilesMsg::SearchSubmit))
            .size(12)
            .padding(Padding::from([5.0, 8.0]))
            .style(input_style(p)),
    ]
    .spacing(6)
    .into()
}

fn search_summary(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    if state.searching {
        return note("Searching…", p.text2);
    }
    if let Some(error) = &state.search_error {
        return note(error, p.err);
    }
    match &state.results {
        Some(found) => text(crate::files_ui::search_summary(found))
            .size(12)
            .color(p.text2)
            .into(),
        None => note(
            "Search the files of this project. Ignored files are skipped.",
            p.text3,
        ),
    }
}

/// The search pane with grouped file results and line previews.
pub(super) fn search(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let mut body = column![search_box(state, p), search_summary(state, p)].spacing(8);
    if let Some(found) = &state.results {
        for file in &found.files {
            body = body.push(text(file.path.clone()).size(12).color(p.accent));
            for item in &file.matches {
                body = body.push(
                    button(
                        row![
                            text(format!("{}", item.line)).size(11).color(p.text3),
                            text(item.text.clone()).size(12).color(p.text),
                        ]
                        .spacing(8),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([3.0, 5.0]))
                    .style(move |_, status| row_style(p, status, false))
                    .on_press(act(FilesMsg::Open(file.path.clone(), Some(item.line)))),
                );
            }
        }
    }
    scrollable(body).height(Length::Fill).into()
}
