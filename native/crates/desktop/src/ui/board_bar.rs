//! The Board's filter row, section heads and notice.

use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{fit_width, font_for, line, text_width, Role};
use iced::alignment::Vertical;
use iced::widget::text::{LineHeight, Wrapping};
use iced::widget::{container, row, stack, text, text_input, Id, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The height of the search box.
pub const SEARCH_HEIGHT: f32 = 34.0;
/// The height of the segments and filter pills.
pub const PILL_HEIGHT: f32 = 30.0;
const VALUE_MAX: f32 = 180.0;
const RESET: f32 = 22.0;
const CHEVRON: f32 = 10.0;

/// A pressable's look: a round fill of `rest`, `hover` under the pointer, and words in `ink`.
fn round(
    rest: Color,
    hover: Color,
    ink: Color,
) -> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(
            if status == iced::widget::button::Status::Hovered {
                hover
            } else {
                rest
            },
        )),
        text_color: ink,
        border: Border {
            radius: R_PILL.into(),
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    }
}

fn words<'a>(content: String, size: f32, font: iced::Font) -> iced::widget::Text<'a> {
    let font = font_for(&content, font);
    text(content)
        .size(super::fonts::penned(size))
        .line_height(LineHeight::Absolute(16.0.into()))
        .font(font)
        .wrapping(Wrapping::None)
}

/// The pill-shaped search box: an icon, the words and the key that jumps to it.
pub fn board_search<'a, M: Clone + 'a>(
    look: &Look,
    id: &'static str,
    hint: &str,
    value: &str,
    on_input: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let (size, line_px, font) = Role::Body.metrics();
    let input = text_input(hint, value)
        .id(Id::new(id))
        .size(size)
        .font(font_for(value, font))
        .line_height(LineHeight::Absolute(line_px.into()))
        .padding(Padding {
            top: (SEARCH_HEIGHT - line_px) / 2.0,
            bottom: (SEARCH_HEIGHT - line_px) / 2.0,
            left: 36.0,
            right: 28.0,
        })
        .width(Length::Fill)
        .on_input(on_input)
        .style(move |_, status| super::field::input_style(&look, status, true, false));
    let glyph = container(super::icon_sized(
        super::icons::SEARCH,
        ICON_SM,
        look.p.text3,
    ))
    .padding(Padding {
        left: 14.0,
        ..Padding::ZERO
    })
    .height(Length::Fixed(SEARCH_HEIGHT))
    .align_y(Vertical::Center);
    let mut layers = stack![input, glyph];
    if value.is_empty() {
        layers = layers.push(
            container(line(&look, Role::Secondary, Ink::Text3, "/"))
                .width(Length::Fill)
                .height(Length::Fixed(SEARCH_HEIGHT))
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(Vertical::Center)
                .padding(Padding {
                    right: SP3,
                    ..Padding::ZERO
                }),
        );
    }
    layers.into()
}

/// One segment: its words, a count that asks for attention, whether it is on and what it sends.
pub struct Segment<'a, M> {
    pub label: &'a str,
    pub count: usize,
    pub on: bool,
    pub press: M,
}

fn segment_width(label: &str, count: usize) -> f32 {
    let mut width = text_width(label, Role::Label, None).ceil() + 20.0;
    if count > 0 {
        width += text_width(&count.to_string(), Role::Secondary, None).ceil() + 6.0;
    }
    width
}

/// The segments side by side and the width they take.
pub fn board_segments<'a, M: Clone + 'a>(
    look: &Look,
    options: Vec<Segment<'a, M>>,
) -> (Element<'a, M>, f32) {
    let mut strip = row![].spacing(SP_H).align_y(Vertical::Center);
    let mut total = 0.0;
    for (index, option) in options.into_iter().enumerate() {
        let width = segment_width(option.label, option.count);
        total += width + if index > 0 { SP_H } else { 0.0 };
        let (fill, on) = look.open_colors((look.accent_soft, look.accent_ink));
        let edge = if option.on {
            look.open_edge()
        } else {
            Color::TRANSPARENT
        };
        let ink = if option.on { on } else { look.p.text2 };
        let mut content = row![words(
            option.label.to_string(),
            13.0,
            super::fonts::ui_medium()
        )]
        .spacing(6)
        .align_y(Vertical::Center);
        if option.count > 0 {
            content = content.push(line(
                look,
                Role::Secondary,
                Ink::Needs,
                option.count.to_string(),
            ));
        }
        let rest = if option.on { fill } else { Color::TRANSPARENT };
        let hover = if option.on { fill } else { look.hover };
        let face = container(content)
            .center_x(Length::Fill)
            .center_y(Length::Fill);
        let plain = round(rest, hover, ink);
        strip = strip.push(
            super::press::press(face)
                .width(Length::Fixed(width))
                .height(Length::Fixed(PILL_HEIGHT))
                .padding(0)
                .on_press(option.press)
                .style(move |theme, status| {
                    let mut style = plain(theme, status);
                    if edge.a > 0.0 {
                        style.border.color = edge;
                        style.border.width = super::paper::line_width();
                    }
                    style
                }),
        );
    }
    (strip.into(), total)
}

/// What a filter pill shows and sends. `reset` is set once the filter is off its resting value.
pub struct Pill<M> {
    pub label: &'static str,
    pub value: String,
    pub open: M,
    pub reset: Option<M>,
}

/// A filter that reads "Author Any", green with an × once set, and the width it takes.
pub fn board_pill<'a, M: Clone + 'a>(look: &Look, pill: Pill<M>) -> (Element<'a, M>, f32) {
    let look = *look;
    let set = pill.reset.is_some();
    let (rest, label_ink, value_ink) = if set {
        (look.accent_soft, look.accent_ink, look.accent_ink)
    } else {
        (look.hover, look.p.text2, look.p.text)
    };
    let strong = super::fonts::ui_semi();
    let value = fit_width(
        &pill.value,
        VALUE_MAX,
        Role::Secondary,
        Some(font_for(&pill.value, strong)),
    );
    let label_width = text_width(pill.label, Role::Secondary, Some(super::fonts::ui_medium()));
    let value_width = text_width(&value, Role::Secondary, Some(font_for(&value, strong)));
    let mut content = row![
        words(pill.label.to_string(), 12.0, super::fonts::ui_medium()).color(label_ink),
        words(value, 12.0, strong).color(value_ink),
    ]
    .spacing(SP1)
    .align_y(Vertical::Center);
    let mut face_width = 12.0 + label_width.ceil() + SP1 + value_width.ceil();
    if !set {
        content = content.push(super::icon_sized(
            super::icons::CHEVRON_DOWN,
            CHEVRON,
            look.p.text2,
        ));
        face_width += SP1 + CHEVRON + 10.0;
    }
    let width = face_width + if set { SP1 + RESET + 4.0 } else { 0.0 };
    let face = container(content)
        .height(Length::Fill)
        .align_y(Vertical::Center)
        .padding(Padding {
            left: 12.0,
            ..Padding::ZERO
        });
    let main = super::press::press(face)
        .width(Length::Fixed(face_width))
        .height(Length::Fill)
        .padding(0)
        .ring(R_PILL)
        .on_press(pill.open)
        .style(move |_, _| iced::widget::button::Style {
            text_color: label_ink,
            ..iced::widget::button::Style::default()
        });
    let mut both = row![main].spacing(SP1).align_y(Vertical::Center);
    if let Some(reset) = pill.reset {
        let cross = container(super::icon_sized(
            super::icons::CLOSE,
            CHEVRON,
            look.accent_ink,
        ))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        let button = super::press::press(cross)
            .width(Length::Fixed(RESET))
            .height(Length::Fixed(RESET))
            .padding(0)
            .on_press(reset)
            .style(round(
                Color::TRANSPARENT,
                alpha(look.accent_ink, 16.0),
                look.accent_ink,
            ));
        both = both.push(super::tip_on(
            &look,
            button,
            format!("Reset {}", pill.label),
        ));
    }
    let shape = container(both)
        .width(Length::Fixed(width))
        .height(Length::Fixed(PILL_HEIGHT))
        .style(move |_| container::Style {
            background: Some(Background::Color(rest)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    (shape.into(), width)
}

/// The thin mark between the segments and the pills.
pub fn board_separator<'a, M: 'a>(look: &Look) -> (Element<'a, M>, f32) {
    let color = look.line;
    let mark = container(Space::new())
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(20.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        });
    (
        container(mark)
            .height(Length::Fixed(PILL_HEIGHT))
            .align_y(Vertical::Center)
            .into(),
        1.0,
    )
}

/// "Clear all": quiet words that reset every pill, and the width they take.
pub fn board_clear<'a, M: Clone + 'a>(look: &Look, press: M) -> (Element<'a, M>, f32) {
    let width = text_width("Clear all", Role::Secondary, None).ceil() + 12.0;
    let (quiet, loud) = (look.p.text3, look.p.text);
    let face = container(words("Clear all".to_string(), 12.0, super::fonts::ui()))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = super::press::press(face)
        .width(Length::Fixed(width))
        .height(Length::Fixed(PILL_HEIGHT))
        .padding(0)
        .on_press(press)
        .style(move |_, status| iced::widget::button::Style {
            text_color: if status == iced::widget::button::Status::Hovered {
                loud
            } else {
                quiet
            },
            ..iced::widget::button::Style::default()
        });
    (button.into(), width)
}

/// A section's heading: a chevron, the title, how many it holds and, when it holds none, a short word on that.
/// Pressing folds the section.
pub fn fold_head<'a, M: Clone + 'a>(
    look: &Look,
    title: &'a str,
    count: usize,
    open: bool,
    empty: Option<&'a str>,
    press: M,
) -> Element<'a, M> {
    let look = *look;
    let chevron = if open {
        super::icons::CHEVRON_DOWN
    } else {
        super::icons::CHEVRON_RIGHT
    };
    let mut content = row![
        super::icon_sized(chevron, 12.0, look.p.text3),
        line(&look, Role::Label, Ink::Text, title),
        line(&look, Role::Secondary, Ink::Text3, count.to_string()),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if let Some(empty) = empty.filter(|_| open && count == 0) {
        content = content.push(
            container(line(&look, Role::Secondary, Ink::Text3, empty)).padding(Padding {
                left: SP2,
                ..Padding::ZERO
            }),
        );
    }
    super::press::press(content)
        .width(Length::Fill)
        .padding(Padding::from([SP1, 0.0]))
        .on_press(press)
        .style(move |_, _| iced::widget::button::Style {
            text_color: look.p.text,
            ..iced::widget::button::Style::default()
        })
        .into()
}

/// The one amber box for what could not be read, with its way out at the end.
pub fn board_notice<'a, M: 'a>(
    look: &Look,
    lead: &str,
    rest: &str,
    action: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let mut spans: Vec<iced::widget::text::Span<'a, ()>> = Vec::new();
    if !lead.is_empty() {
        spans.push(
            iced::widget::span(lead.to_string())
                .color(look.needs_ink)
                .font(super::fonts::ui_medium()),
        );
        spans.push(iced::widget::span(" "));
    }
    spans.push(iced::widget::span(rest.to_string()));
    let message = iced::widget::rich_text(spans)
        .size(super::fonts::penned(13.0))
        .color(look.p.text)
        .font(font_for(rest, super::fonts::ui()))
        .width(Length::Fill);
    let fill = look.needs_soft;
    container(
        row![message, action.into()]
            .spacing(SP3)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([9.0, 14.0]))
    .style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: R_TILE.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}
