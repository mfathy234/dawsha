//! Shared Markdown text and media preview components.

use super::glyph_fonts::settled;
use super::{fonts, look::Look, tokens, typo::Role};
use dawsha_files::{MarkdownSpan, MarkdownStyle};
use iced::font::{Style, Weight};
use iced::widget::text::{LineHeight, Rich, Span};
use iced::widget::{column, container, image, rich_text, row, svg};
use iced::{ContentFit, Element, Length, Pixels};

/// Renders Markdown inline styles with the design system's text roles.
pub fn markdown_text<M: 'static>(
    look: &Look,
    role: Role,
    spans: Vec<MarkdownSpan>,
) -> Element<'static, M> {
    let (size, line, default_font) = role.metrics();
    let contains_arabic = spans.iter().any(|span| span.text.chars().any(is_arabic));
    let mut rich_spans = Vec::new();
    for span in spans {
        let mut font = if contains_arabic && span.style != MarkdownStyle::Code {
            let mut font = fonts::arabic();
            font.weight = default_font.weight;
            font
        } else {
            default_font
        };
        let ink = match span.style {
            MarkdownStyle::Plain => role.default_ink(),
            MarkdownStyle::Emphasis => {
                font.style = Style::Italic;
                role.default_ink()
            }
            MarkdownStyle::Strong => {
                font.weight = Weight::Bold;
                font = settled(font);
                role.default_ink()
            }
            MarkdownStyle::Code => {
                font = fonts::mono();
                role.default_ink()
            }
        };
        let mut piece = span_piece(span.text.clone(), size, line, font, look.ink(ink));
        if span.link.is_some() {
            piece = piece.underline(true);
        }
        rich_spans.push(piece);
        if let Some(target) = &span.link {
            rich_spans.push(span_piece(
                format!(" ({target})"),
                size,
                line,
                default_font,
                look.p.text3,
            ));
        }
    }
    Rich::with_spans(rich_spans)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .width(Length::Fill)
        .into()
}

/// Renders text segments with verified file references as clickable links using a text role.
pub fn linked_text<M: 'static, L: Clone + 'static>(
    look: &Look,
    role: Role,
    segments: Vec<(String, Option<L>)>,
    on_click: impl Fn(L) -> M + 'static,
) -> Element<'static, M> {
    let (size, line, font) = role.metrics();
    let contains_arabic = segments.iter().any(|(text, _)| text.chars().any(is_arabic));
    let font = if contains_arabic {
        fonts::with_family(font, fonts::arabic())
    } else {
        font
    };
    let mut spans = Vec::with_capacity(segments.len());
    for (text, link) in segments {
        let (color, underline) = if link.is_some() {
            (look.ink(super::Ink::Accent), true)
        } else {
            (look.ink(role.default_ink()), false)
        };
        let mut piece = Span::<L>::new(text)
            .size(size)
            .line_height(LineHeight::Absolute(Pixels(line)))
            .font(font)
            .color(color)
            .underline(underline);
        if let Some(link) = link {
            piece = piece.link(link);
        }
        spans.push(piece);
    }
    rich_text(spans)
        .on_link_click(on_click)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .into()
}

/// Renders a Markdown table with a shared column grid and a distinct header row.
pub fn markdown_table<M: 'static>(
    look: &Look,
    rows: Vec<(bool, Vec<Vec<MarkdownSpan>>)>,
) -> Element<'static, M> {
    let mut table = column![].spacing(tokens::SP1);
    for (header, cells) in rows {
        let mut row_view = row![].spacing(tokens::SP1).width(Length::Fill);
        for cell in cells {
            let content = markdown_text(look, if header { Role::Label } else { Role::Body }, cell);
            row_view = row_view.push(
                container(content)
                    .width(Length::FillPortion(1))
                    .padding(tokens::SP2),
            );
        }
        table = table.push(row_view);
    }
    super::table_frame(look, table)
}

/// Shows bounded raster image bytes inside a fitted preview region.
pub fn image_preview<'a, M: 'a>(data: Vec<u8>) -> Element<'a, M> {
    let handle = image::Handle::from_bytes(data);
    container(image(handle).content_fit(ContentFit::Contain))
        .width(Length::Fill)
        .height(Length::Fixed(560.0))
        .into()
}

/// Shows a retained raster image in a large fitted view without copying its bytes.
pub fn image_full_handle<'a, M: 'a>(handle: image::Handle, height: f32) -> Element<'a, M> {
    container(
        image(handle)
            .width(Length::Fill)
            .height(Length::Shrink)
            .content_fit(ContentFit::Contain),
    )
    .max_height(height.max(0.0))
    .into()
}

/// Shows a small validated image attachment in the Chat composer.
pub fn image_thumbnail<'a, M: 'a>(look: &Look, data: Vec<u8>) -> Element<'a, M> {
    let look = *look;
    let handle = image::Handle::from_bytes(data);
    image_thumbnail_handle(&look, handle)
}

/// Shows a small image using a handle retained by the caller.
pub fn image_thumbnail_handle<'a, M: 'a>(look: &Look, handle: image::Handle) -> Element<'a, M> {
    let look = *look;
    container(image(handle).content_fit(ContentFit::Contain))
        .width(Length::Fixed(128.0))
        .height(Length::Fixed(88.0))
        .padding(tokens::SP1)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| picture_style(&look))
        .into()
}

/// A picture fitted into a room of this size, with nothing drawn round it.
pub fn image_preview_sized<'a, M: 'a>(
    handle: image::Handle,
    width: f32,
    height: f32,
) -> Element<'a, M> {
    image(handle)
        .content_fit(ContentFit::Contain)
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

/// A picture as wide as the thread allows, keeping its shape, in a card.
pub fn image_in_thread<'a, M: 'a>(look: &Look, handle: image::Handle) -> Element<'a, M> {
    let look = *look;
    container(image(handle).width(Length::Fill))
        .padding(tokens::SP2)
        .style(move |_| picture_style(&look))
        .into()
}

/// A card with the corners of the message bubble beside it.
fn picture_style(look: &Look) -> container::Style {
    let mut style = super::card::card_style(look);
    style.border.radius = tokens::R_TILE.into();
    style
}

/// Shows SVG bytes inside a fitted preview region.
pub fn svg_preview<'a, M: 'a>(data: Vec<u8>) -> Element<'a, M> {
    let handle = svg::Handle::from_memory(data);
    container(svg(handle))
        .width(Length::Fill)
        .height(Length::Fixed(560.0))
        .into()
}

fn span_piece<'a>(
    text: String,
    size: f32,
    line: f32,
    font: iced::Font,
    color: iced::Color,
) -> Span<'a> {
    Span::new(text)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .font(font)
        .color(color)
}

fn is_arabic(character: char) -> bool {
    ('\u{0600}'..='\u{06ff}').contains(&character)
        || ('\u{0750}'..='\u{077f}').contains(&character)
        || ('\u{08a0}'..='\u{08ff}').contains(&character)
}
