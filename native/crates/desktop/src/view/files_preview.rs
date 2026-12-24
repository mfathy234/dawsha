//! The preview of a tab: a Markdown page, a picture or a diagram.

use super::files_preview_diagram;
use crate::app::files::preview::{
    diagram_kind, file_kind, page_id, previewing, Content, FileKind, Page, Part, PreviewMsg,
};
use crate::app::sessions::SessionsMsg;
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, FilesState, TabBody};
use crate::ui::chat_text::{self, Ctx, Marks, REPLY};
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, ContentFit, Element, Length};

const PAGE_WIDTH: f32 = 820.0;
const EMBEDDED_HEIGHT: f32 = 440.0;

fn say(message: PreviewMsg) -> Msg {
    Msg::Files(FilesMsg::Preview(message))
}

/// The preview of the tab, or nothing when the tab shows its source.
pub(super) fn view<'a>(state: &'a FilesState, path: &str, look: &Look) -> Option<Element<'a, Msg>> {
    if !previewing(state, path) {
        return None;
    }
    let failed = state
        .tabs
        .iter()
        .any(|tab| tab.path == path && matches!(tab.body, TabBody::Failed(_)));
    let Some(page) = state.previews.pages.get(path) else {
        return (!failed || file_kind(path) == Some(FileKind::Raster)).then(|| loading(look));
    };
    Some(match &page.content {
        Content::Loading => loading(look),
        Content::Failed(error) => ui::error_block(
            look,
            "This preview could not be opened",
            error.clone(),
            None,
            Vec::new(),
        ),
        Content::Markdown(parts) => markdown(page, parts, look),
        Content::Html => super::html_view::files(look, path),
        Content::Diagram => match page.diagrams.first() {
            Some(diagram) => files_preview_diagram::view(look, diagram, 0, false),
            None => loading(look),
        },
        Content::Svg(handle, size) => picture(
            look,
            path,
            *size,
            iced::widget::svg(handle.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::ScaleDown)
                .into(),
        ),
        Content::Image(handle, size) => {
            let now = fitted(handle.clone());
            match state.scm.image_base.as_ref().filter(|(of, _)| of == path) {
                Some((_, base)) => {
                    let base = fitted(iced::widget::image::Handle::from_bytes(base.clone()));
                    row![compared(look, "Main", base), compared(look, "Now", now)]
                        .spacing(ui::tokens::SP3)
                        .padding(ui::tokens::SP4)
                        .into()
                }
                None => picture(look, path, *size, now),
            }
        }
    })
}

fn loading<'a>(look: &Look) -> Element<'a, Msg> {
    container(ui::loading(look, "Loading the preview…"))
        .padding(ui::tokens::SP4)
        .into()
}

fn fitted<'a>(handle: iced::widget::image::Handle) -> Element<'a, Msg> {
    iced::widget::image(handle)
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(ContentFit::ScaleDown)
        .into()
}

fn compared<'a>(look: &Look, label: &'static str, picture: Element<'a, Msg>) -> Element<'a, Msg> {
    column![ui::tc(look, Role::Caption, Ink::Text2, label), picture]
        .spacing(ui::tokens::SP1)
        .width(Length::Fill)
        .into()
}

/// A picture under its name and size.
fn picture<'a>(
    look: &Look,
    path: &str,
    bytes: usize,
    picture: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let note = format!("\u{200E}{path} · {} KB", ((bytes + 512) / 1024).max(1));
    column![
        container(ui::tc(look, Role::Secondary, Ink::Text2, note))
            .padding([ui::tokens::SP2, ui::tokens::SP4]),
        container(picture)
            .center(Length::Fill)
            .padding(ui::tokens::SP4),
    ]
    .into()
}

fn markdown<'a>(page: &'a Page, parts: &'a [Part], look: &Look) -> Element<'a, Msg> {
    if parts.is_empty() {
        return ui::empty(
            look,
            "Empty Markdown file",
            "This file has no content to preview.",
            Vec::new(),
        );
    }
    let links = |_: &str| Vec::new();
    let web = |url| Msg::Sessions(SessionsMsg::OpenLink(url));
    let local = |url: &str| {
        let scheme = url
            .split(['/', '#', '?'])
            .next()
            .unwrap_or("")
            .contains(':');
        (!scheme && !url.starts_with('#')).then(|| say(PreviewMsg::Link(url.to_string())))
    };
    let copy = |text| say(PreviewMsg::CopyText(text));
    let drawing = |lang: &str, source: &str| {
        let kind = diagram_kind(lang)?;
        let (index, diagram) = page
            .diagrams
            .iter()
            .enumerate()
            .find(|(_, diagram)| diagram.kind == kind && *diagram.source == *source)?;
        Some(
            container(files_preview_diagram::view(look, diagram, index, true))
                .height(Length::Fixed(EMBEDDED_HEIGHT))
                .into(),
        )
    };
    let marks = Marks::default();
    let ctx = Ctx {
        look,
        ink: Ink::Text,
        scale: REPLY,
        fill: true,
        room: f32::INFINITY,
        links: &links,
        web: &web,
        local: &local,
        copy: &copy,
        diagram: &drawing,
        marks: &marks,
        select: None,
    };
    let mut body = Column::new().spacing(ui::tokens::SP3);
    for part in parts {
        body = body.push(match part {
            Part::Text(blocks) => chat_text::blocks(&ctx, blocks),
            Part::Picture(handle) => iced::widget::image(handle.clone())
                .content_fit(ContentFit::ScaleDown)
                .into(),
            Part::Drawing(handle) => iced::widget::svg(handle.clone())
                .width(Length::Shrink)
                .height(Length::Shrink)
                .into(),
            Part::Missing(words) => ui::tc(look, Role::Caption, Ink::Text3, words.clone()).into(),
        });
    }
    let page = container(body.width(Length::Fill)).max_width(PAGE_WIDTH);
    ui::layout::page_scroll(
        look,
        Some(page_id()),
        column![page, Space::new()].align_x(Alignment::Start),
    )
}

/// The question before PlantUML is downloaded.
pub(super) fn with_confirm<'a>(
    app: &'a App,
    look: &Look,
    screen: Element<'a, Msg>,
) -> Element<'a, Msg> {
    if !app.files.previews.ask_download {
        return screen;
    }
    let words = format!(
        "{} is downloaded from {} and kept in {}. It is used only when its SHA-256 matches the released file.",
        crate::plantuml::JAR_NAME,
        crate::plantuml::JAR_URL,
        crate::plantuml::own_jar().display()
    );
    let cancel = say(PreviewMsg::AskDownload(false));
    let card = ui::dialog_card(
        look,
        540.0,
        column![
            ui::t(look, Role::DialogTitle, "Download PlantUML?"),
            ui::tc(look, Role::Secondary, Ink::Text2, words),
            row![
                iced::widget::space::horizontal(),
                ui::btn(look, ui::Kind::Ghost, "Cancel").on_press(cancel.clone()),
                ui::btn(look, ui::Kind::Primary, "Download PlantUML")
                    .on_press(say(PreviewMsg::Download)),
            ]
            .spacing(ui::tokens::SP2),
        ]
        .spacing(ui::tokens::SP3),
    );
    ui::modal(look, screen, card, cancel)
}
