//! The file tabs and the source view around the editor surface.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState, TabBody};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Kind, Look};
use iced::widget::{column, row};
use iced::Element;

/// Draws the selected file with the existing syntax-coloured editor, or its empty state.
pub(super) fn viewer(
    state: &FilesState,
    p: Palette,
    dark: bool,
    font_size: f32,
) -> Element<'_, Msg> {
    let look = Look::new(p);
    let Some(tab) = state.active.and_then(|index| state.tabs.get(index)) else {
        return ui::empty(
            &look,
            "Open a file",
            "Choose a file in the explorer to view its contents.",
            Vec::new(),
        );
    };
    if let Some(document) = state.editors.get(&tab.path) {
        return ui::code_editor_view(document, state.editor_focus, p, dark, font_size);
    }
    match &tab.body {
        TabBody::Loading => ui::loading(&look, "Opening file…"),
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
pub(super) fn tabs(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut items = Vec::new();
    for (index, tab) in state.tabs.iter().enumerate() {
        let dirty = state
            .editors
            .get(&tab.path)
            .is_some_and(crate::app::files::editor::EditorDocument::is_dirty);
        let label = tab.path.clone();
        let mut item = ui::tab(
            label,
            state.active == Some(index),
            Msg::Files(FilesMsg::ActivateTab(index)),
        );
        let unsaved: Element<'_, Msg> = if dirty {
            ui::chip::<Msg>(&look, ui::Tone::Needs, "Unsaved").into()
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
        items.push(item);
    }
    let tabs = ui::tabs(&look, true, items);
    let mut header = row![tabs].spacing(ui::tokens::SP2);
    if state
        .active_path()
        .is_some_and(|path| state.editors.contains_key(path))
    {
        header = header.push(
            ui::btn(&look, Kind::Default, "Ask agent")
                .size(ui::Size::Sm)
                .on_press(Msg::Files(FilesMsg::AskAgent)),
        );
    }
    column![header].spacing(ui::tokens::SP1).into()
}
