//! The file tabs and the source view around the editor surface.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState, TabBody};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Look};
use iced::Element;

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
pub(super) fn tabs(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut items = Vec::new();
    for (index, tab) in state.tabs.iter().enumerate() {
        let dirty = state
            .editors
            .get(&tab.path)
            .is_some_and(crate::app::files::editor::EditorDocument::is_dirty);
        let mut item = ui::tab(
            format!("\u{200E}{}", tab_label(state, &tab.path)),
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
    ui::tabs(&look, true, items)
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

/// Encoding choices for the active file; dirty documents cannot be reopened until they are saved or discarded.
pub(super) fn encoding_picker(state: &FilesState, p: Palette) -> Option<Element<'static, Msg>> {
    let path = state.active_path()?;
    let document = state.editors.get(path);
    let needs_encoding = state
        .tabs
        .iter()
        .find(|tab| tab.path == path)
        .is_some_and(|tab| matches!(&tab.body, crate::files_ui::TabBody::Failed(error) if error == crate::files_load::ENCODING_NOTE));
    if document.is_none() && !needs_encoding {
        return None;
    }
    let look = Look::new(p);
    let disabled = document.is_some_and(|document| document.is_dirty());
    let mut choice_elements = Vec::new();
    for choice in crate::file_encoding::CHOICES {
        let current = document.is_some_and(|document| {
            document.encoding == choice.id
                || (document.encoding == "utf8bom" && choice.id == "utf8")
        });
        let tone = if current {
            ui::Tone::Accent
        } else {
            ui::Tone::Muted
        };
        let chip = ui::chip::<Msg>(&look, tone, choice.label);
        choice_elements.push(if disabled || current {
            chip.into()
        } else {
            chip.on_press(Msg::Files(FilesMsg::ReopenEncoding(choice.id.to_string())))
                .into()
        });
    }
    let choices = iced::widget::row(choice_elements)
        .spacing(ui::tokens::SP1)
        .wrap();
    Some(
        iced::widget::column![
            ui::group_header(&look, "Reopen with encoding", Vec::new()),
            choices,
        ]
        .spacing(ui::tokens::SP1)
        .into(),
    )
}
