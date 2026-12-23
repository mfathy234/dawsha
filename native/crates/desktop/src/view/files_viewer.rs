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
    dark: bool,
    font_size: f32,
    jar: &str,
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
    if let Some(document) = state.editors.get(&tab.path) {
        return ui::code_editor_view(document, state.editor_focus, dark, font_size);
    }
    if let Some(root) = state.folder.as_deref() {
        if matches!(
            dawsha_files::PreviewKind::for_path(&tab.path),
            Some(
                dawsha_files::PreviewKind::Markdown
                    | dawsha_files::PreviewKind::Image
                    | dawsha_files::PreviewKind::Html
                    | dawsha_files::PreviewKind::PlantUml
                    | dawsha_files::PreviewKind::Mermaid
            )
        ) {
            return match dawsha_files::preview_file(root, &tab.path) {
                Ok(dawsha_files::PreviewState::DiagramSource {
                    kind: dawsha_files::PreviewKind::PlantUml,
                    text,
                }) => plantuml_body(jar, root, &tab.path, text, &look),
                Ok(preview) => preview_body(preview, state, &look),
                Err(error) => ui::error_block(
                    &look,
                    "This preview could not be opened",
                    error,
                    None,
                    Vec::new(),
                ),
            };
        }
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

fn preview_body(
    preview: dawsha_files::PreviewState,
    state: &FilesState,
    look: &Look,
) -> Element<'static, Msg> {
    use dawsha_files::PreviewState;
    match preview {
        PreviewState::Markdown { blocks } => markdown_body(blocks, look),
        PreviewState::Source { text } => source_card(text, look),
        PreviewState::Image { mime, data } => {
            if let (Some(path), Some((base_path, base))) =
                (state.active_path(), state.scm.image_base.as_ref())
            {
                if path == base_path {
                    return ui::page(
                        look,
                        iced::widget::column![
                            ui::section(
                                look,
                                "Main version",
                                None,
                                ui::image_preview(base.clone())
                            ),
                            ui::section(look, "Working file", None, ui::image_preview(data)),
                        ]
                        .spacing(ui::tokens::SP3),
                    );
                }
            }
            let preview = if mime == "image/svg+xml" {
                ui::svg_preview(data)
            } else {
                ui::image_preview(data)
            };
            ui::card(look, preview).into()
        }
        PreviewState::DiagramSvg { kind, svg } => {
            let label = match kind {
                dawsha_files::PreviewKind::Mermaid => "Mermaid",
                _ => "Diagram",
            };
            ui::card_headed(look, label, Vec::new(), ui::svg_preview(svg)).into()
        }
        PreviewState::DiagramSource { kind, text } => {
            let label = match kind {
                dawsha_files::PreviewKind::PlantUml => "PlantUML",
                _ => "Mermaid",
            };
            let content = iced::widget::column![
                ui::callout(
                    look,
                    ui::Severity::Info,
                    "This diagram could not be rendered, so its source is shown.",
                    None
                ),
                source_body(text, look),
            ]
            .spacing(ui::tokens::SP2);
            ui::card(
                look,
                iced::widget::column![ui::group_header(look, label, Vec::new()), content],
            )
            .into()
        }
        PreviewState::TooLarge { message } => ui::empty_line(look, message),
    }
}

/// The drawing of a PlantUML file, or its source with why there is none yet.
fn plantuml_body(
    jar: &str,
    root: &str,
    path: &str,
    text: String,
    look: &Look,
) -> Element<'static, Msg> {
    let (note, severity) = match crate::plantuml::drawing(jar, root, path, &text) {
        Some(Ok(svg)) => {
            return ui::card_headed(look, "PlantUML", Vec::new(), ui::svg_preview(svg)).into()
        }
        Some(Err(why)) => (why, ui::Severity::Warning),
        None => ("Drawing the diagram…".to_string(), ui::Severity::Info),
    };
    let content = iced::widget::column![
        ui::callout(look, severity, note, None),
        source_body(text, look),
    ]
    .spacing(ui::tokens::SP2);
    ui::card(
        look,
        iced::widget::column![ui::group_header(look, "PlantUML", Vec::new()), content],
    )
    .into()
}

fn markdown_body(blocks: Vec<dawsha_files::MarkdownBlock>, look: &Look) -> Element<'static, Msg> {
    use dawsha_files::MarkdownBlock;
    if blocks.is_empty() {
        return ui::empty(
            look,
            "Empty Markdown file",
            "This file has no content to preview.",
            Vec::new(),
        );
    }
    let mut content = iced::widget::column![]
        .spacing(ui::tokens::SP2)
        .padding(ui::tokens::SP4);
    let mut pending = blocks.into_iter().peekable();
    while let Some(block) = pending.next() {
        if let MarkdownBlock::TableRow { header, cells } = block {
            let mut rows = vec![(header, cells)];
            while matches!(pending.peek(), Some(MarkdownBlock::TableRow { .. })) {
                if let Some(MarkdownBlock::TableRow { header, cells }) = pending.next() {
                    rows.push((header, cells));
                }
            }
            content = content.push(ui::markdown_table(look, rows));
        } else {
            content = content.push(markdown_block(block, look));
        }
    }
    ui::card(look, iced::widget::scrollable(content)).into()
}

pub(super) fn markdown_block(
    block: dawsha_files::MarkdownBlock,
    look: &Look,
) -> Element<'static, Msg> {
    use dawsha_files::{MarkdownBlock, MarkdownSpan, MarkdownStyle};
    match block {
        MarkdownBlock::Heading { level, spans } => {
            let role = if level <= 2 {
                ui::Role::SectionTitle
            } else {
                ui::Role::CardTitle
            };
            ui::markdown_text(look, role, spans)
        }
        MarkdownBlock::Paragraph { spans } => ui::markdown_text(look, ui::Role::Body, spans),
        MarkdownBlock::ListItem { marker, mut spans } => {
            spans.insert(
                0,
                MarkdownSpan {
                    text: format!("{marker} "),
                    style: MarkdownStyle::Strong,
                    link: None,
                },
            );
            ui::markdown_text(look, ui::Role::Body, spans)
        }
        MarkdownBlock::CodeBlock { language, text } => {
            let label =
                language.map_or_else(|| "Code".to_string(), |name| format!("Code · {name}"));
            ui::card_headed(look, label, Vec::new(), source_body(text, look)).into()
        }
        MarkdownBlock::DiagramSvg { svg, .. } => ui::card(look, ui::svg_preview(svg)).into(),
        MarkdownBlock::BlockQuote { mut spans } => {
            spans.insert(
                0,
                MarkdownSpan {
                    text: "❝ ".to_string(),
                    style: MarkdownStyle::Strong,
                    link: None,
                },
            );
            ui::card(look, ui::markdown_text(look, ui::Role::Body, spans)).into()
        }
        MarkdownBlock::Spacer | MarkdownBlock::TableRow { .. } => ui::empty_line(look, ""),
    }
}

fn source_card(text: String, look: &Look) -> Element<'static, Msg> {
    ui::card(look, source_body(text, look)).into()
}

fn source_body(text: String, look: &Look) -> iced::widget::Column<'static, Msg> {
    let mut content = iced::widget::column![]
        .spacing(ui::tokens::SP1)
        .padding(ui::tokens::SP4);
    for line in text.lines() {
        content = content.push(ui::t(look, ui::Role::Mono, line.to_string()));
    }
    content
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
