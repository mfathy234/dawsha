//! The file tabs and the source view around the editor surface.

use crate::app::Msg;
use crate::files_shell::ShellMsg;
use crate::files_ui::{FilesMsg, FilesState, TabBody};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Look};
use iced::widget::row;
use iced::{Element, Length};

/// From this many tabs the list of them all has its own button.
const MANY_TABS: usize = 6;
const TAB_NAME: f32 = 220.0;
/// What a tab takes beside its name: padding, file mark, close button and the gaps between them.
const TAB_AROUND: f32 = 2.0 * ui::tokens::SP3 + ui::MARK_WIDTH + 42.0;
const TAB_DOT: f32 = 8.0;
/// The room the "All open files" button takes.
const TAB_LIST: f32 = 28.0;

/// Draws the selected file with the existing syntax-coloured editor, or its empty state.
pub(super) fn viewer<'a>(
    state: &'a FilesState,
    p: Palette,
    options: super::files_editor::Options,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let Some(tab) = state.active.and_then(|index| state.tabs.get(index)) else {
        return ui::empty_page(
            &look,
            ui::icons::FOLDER,
            "Open a file",
            "",
            vec![
                ui::btn(&look, ui::Kind::Default, "Find a file")
                    .hint("Ctrl+P")
                    .on_press(Msg::Files(FilesMsg::FocusFileFilter))
                    .into(),
                ui::btn(&look, ui::Kind::Ghost, "Search in project")
                    .icon(ui::icons::SEARCH)
                    .on_press(Msg::Files(FilesMsg::SetMode(
                        crate::files_ui::FilesMode::Search,
                    )))
                    .into(),
            ],
        );
    };
    if let Some(preview) = super::files_preview::view(state, &tab.path, &look) {
        return preview;
    }
    if let Some(document) = state.editors.get(&tab.path) {
        return super::files_editor::surface(state, &tab.path, document, p, options);
    }
    match &tab.body {
        TabBody::Loading => iced::widget::container(ui::loading(&look, "Opening file…"))
            .padding(ui::tokens::SP4)
            .into(),
        TabBody::Failed(error) => ui::error_block(
            &look,
            "This file could not be opened",
            error.clone(),
            None,
            Vec::new(),
        ),
        TabBody::Ready(file) if file.note.is_some() && file.lines.is_empty() => {
            ui::empty_line(&look, file.note.clone().unwrap_or_default())
        }
        TabBody::Ready(file) => {
            ui::code_file_lines(&file.lines, &file.spans, file.note.as_deref(), p)
        }
    }
}

/// Tabs for open files, including dirty-state marks and close actions.
pub(super) fn tabs(state: &FilesState, p: Palette, dark: bool) -> Element<'_, Msg> {
    let strip = iced::widget::responsive(move |size| strip(state, p, dark, size.width));
    ui::region(p.chrome, strip)
        .width(Length::Fill)
        .height(Length::Fixed(ui::tokens::H_XL))
        .into()
}

/// The first tab drawn, so the open one is always in view: the strip's start when it fits from there,
/// else the last full run of tabs, else the open tab itself.
fn first_shown(widths: &[f32], active: usize, room: f32) -> usize {
    let span = |from: usize, to: usize| {
        widths[from..=to].iter().sum::<f32>() + ui::tokens::SP_H * (to - from) as f32
    };
    if span(0, active) <= room {
        return 0;
    }
    let last = widths.len() - 1;
    let tail = (0..=last)
        .find(|&from| span(from, last) <= room)
        .unwrap_or(last);
    tail.min(active)
}

fn strip<'a>(state: &'a FilesState, p: Palette, dark: bool, width: f32) -> Element<'a, Msg> {
    let look = Look::new(p);
    let names: Vec<String> = state
        .tabs
        .iter()
        .map(|tab| {
            let label = tab_label(state, &tab.path);
            ui::fit_width(&label, TAB_NAME, ui::Role::Label, None)
        })
        .collect();
    let unsaved_at = |path: &str| {
        state
            .editors
            .get(path)
            .is_some_and(crate::app::files::editor::EditorDocument::is_dirty)
    };
    let widths: Vec<f32> = state
        .tabs
        .iter()
        .zip(&names)
        .map(|(tab, name)| {
            let dot = if unsaved_at(&tab.path) { TAB_DOT } else { 0.0 };
            TAB_AROUND + ui::text_width(name, ui::Role::Label, None) + dot
        })
        .collect();
    let all = widths.iter().sum::<f32>() + ui::tokens::SP_H * widths.len() as f32;
    let listed = all > width || state.tabs.len() >= MANY_TABS;
    let room = if listed { width - TAB_LIST } else { width };
    let first = first_shown(&widths, state.active.unwrap_or(0), room);

    let mut items = Vec::new();
    for (index, (tab, name)) in state.tabs.iter().zip(names).enumerate().skip(first) {
        let dirty = unsaved_at(&tab.path);
        let mut item = ui::tab(
            format!("\u{200E}{name}"),
            state.active == Some(index),
            Msg::Files(FilesMsg::ActivateTab(index)),
        );
        item.lead = Some(ui::file_mark(&look, &tab.path));
        item.on_hover = Some((
            Msg::Files(FilesMsg::TabHover(Some(index))),
            Msg::Files(FilesMsg::TabHover(None)),
        ));
        item.italic = state.preview_tab.as_deref() == Some(tab.path.as_str());
        let unsaved: Element<'_, Msg> = if dirty {
            ui::tip_on(
                &look,
                ui::tc(&look, ui::Role::Body, ui::Ink::Text2, "\u{2022}"),
                "Unsaved changes",
            )
        } else {
            iced::widget::Space::new().into()
        };
        item.extra = Some(
            iced::widget::row![
                unsaved,
                ui::icon_btn(
                    &look,
                    ui::icons::CLOSE_SMALL,
                    "Close file",
                    IconSize::Sm,
                    false,
                    Some(Msg::Files(FilesMsg::CloseTab(index))),
                ),
            ]
            .spacing(ui::tokens::SP1)
            .into(),
        );
        item.on_right = Some(Msg::Files(FilesMsg::Shell(ShellMsg::TabMenu(
            tab.path.clone(),
        ))));
        items.push(item);
    }
    let strip = ui::file_tabs(&look, ui::code_editor::fill(dark), items);
    if !listed {
        return strip;
    }
    row![
        iced::widget::container(strip)
            .width(Length::Fill)
            .clip(true),
        ui::icon_btn(
            &look,
            ui::icons::CHEVRON_DOWN,
            "All open files",
            IconSize::Sm,
            state.shell.all_tabs,
            Some(Msg::Files(FilesMsg::Shell(ShellMsg::AllTabs(true)))),
        ),
    ]
    .align_y(iced::Alignment::Center)
    .into()
}

/// A tab says the file name, with its folder only when another tab has the same name.
fn tab_label(state: &FilesState, path: &str) -> String {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let twice = state
        .tabs
        .iter()
        .any(|tab| tab.path != path && tab.path.rsplit('/').next() == Some(name));
    let parent = folder.rsplit('/').next().unwrap_or_default();
    if twice && !parent.is_empty() {
        format!("{parent}/{name}")
    } else {
        name.to_string()
    }
}
