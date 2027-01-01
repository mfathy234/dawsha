//! Multi-line text boxes in wells: the plain mono area and the JSON editor.

use super::look::{alpha, Look};
use super::tokens::*;
use super::typo::{text_width, Role};
use iced::advanced::text::highlighter::{Format, Highlighter};
use iced::widget::text::{LineHeight, Wrapping};
use iced::widget::{column, container, row, scrollable, text, text_editor};
use iced::{Background, Border, Color, Element, Length, Padding};

pub(super) const AREA_SIZE: f32 = 12.0;
pub(super) const AREA_LINE: f32 = 18.0;
/// Above this many lines a JSON box scrolls by itself and shows no line numbers.
const MAX_NUMBERED_LINES: usize = 3000;

/// What a text area or drop button stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// The recessed well, on a pane or a card.
    Well,
    /// The pane colour, inside a well-coloured card.
    Pane,
}

pub(super) fn ground_color(look: &Look, ground: Ground) -> Color {
    match ground {
        Ground::Well => look.p.well,
        Ground::Pane => look.p.surface,
    }
}

pub(super) fn ring(look: &Look) -> Color {
    look.field_ring
}

fn editor_style(look: &Look, status: text_editor::Status, fill: Color) -> text_editor::Style {
    let focused = matches!(status, text_editor::Status::Focused { .. });
    text_editor::Style {
        background: Background::Color(fill),
        border: Border {
            color: if focused {
                look.field_focus
            } else {
                ring(look)
            },
            width: 1.0,
            radius: R_TILE.into(),
        },
        placeholder: look.p.text3,
        value: look.p.text,
        selection: alpha(look.p.accent, 35.0),
    }
}

/// A multi-line box in the mono face, `height` pixels tall, scrolling inside itself. An output
/// box passes an `on_action` that ignores edits, so its text can still be selected and copied.
pub fn area<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    placeholder: &'a str,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: f32,
    ground: Ground,
) -> Element<'a, M> {
    let look = *look;
    // Whole lines only: a part line would be drawn over the box's lower edge.
    let height = ((height - 2.0 * SP2) / AREA_LINE).floor() * AREA_LINE + 2.0 * SP2;
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .placeholder(placeholder)
        .on_action(on_action)
        .font(super::fonts::mono())
        .size(AREA_SIZE)
        .line_height(LineHeight::Absolute(AREA_LINE.into()))
        .wrapping(Wrapping::WordOrGlyph)
        .height(Length::Fixed(height))
        .padding(Padding::from([SP2, SP3]))
        .style(move |_, status| editor_style(&look, status, ground_color(&look, ground)))
        .into()
}

/// VS Code's Dark+ and Light+ colours for JSON, which the released editor uses.
struct JsonColors {
    light: bool,
    line: usize,
}

impl Highlighter for JsonColors {
    type Settings = bool;
    type Highlight = Color;
    type Iterator<'a> = std::vec::IntoIter<(std::ops::Range<usize>, Color)>;

    fn new(light: &bool) -> Self {
        Self {
            light: *light,
            line: 0,
        }
    }
    fn update(&mut self, light: &bool) {
        self.light = *light;
        self.line = 0;
    }
    fn change_line(&mut self, line: usize) {
        self.line = self.line.min(line);
    }
    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        self.line += 1;
        json_spans(line, self.light).into_iter()
    }
    fn current_line(&self) -> usize {
        self.line
    }
}

fn json_spans(line: &str, light: bool) -> Vec<(std::ops::Range<usize>, Color)> {
    let pick = |dark: (u8, u8, u8), day: (u8, u8, u8)| {
        let (r, g, b) = if light { day } else { dark };
        Color::from_rgb8(r, g, b)
    };
    let key = pick((0x9c, 0xdc, 0xfe), (0xe5, 0x00, 0x00));
    let string = pick((0xce, 0x91, 0x78), (0xa3, 0x15, 0x15));
    let number = pick((0xb5, 0xce, 0xa8), (0x09, 0x86, 0x58));
    let word = pick((0x56, 0x9c, 0xd6), (0x00, 0x00, 0xff));
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let start = at;
        if byte == b'"' {
            at += 1;
            while let Some(&next) = bytes.get(at) {
                at += if next == b'\\' { 2 } else { 1 };
                if next == b'"' {
                    break;
                }
            }
            at = at.min(bytes.len());
            while !line.is_char_boundary(at) {
                at += 1;
            }
            let is_key = line
                .get(at..)
                .is_some_and(|rest| rest.trim_start().starts_with(':'));
            spans.push((start..at, if is_key { key } else { string }));
        } else if byte.is_ascii_digit() || byte == b'-' {
            while bytes
                .get(at)
                .is_some_and(|b| b.is_ascii_digit() || b"+-.eE".contains(b))
            {
                at += 1;
            }
            spans.push((start..at, number));
        } else if byte.is_ascii_alphabetic() {
            while bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
                at += 1;
            }
            spans.push((start..at, word));
        } else {
            at += 1;
        }
    }
    spans
}

/// A JSON box as the released editor draws it: line numbers, coloured tokens, long lines wrapped.
pub fn json_area<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    placeholder: &'a str,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    width: f32,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    let paper = look.p.well;
    let (ink, gutter) = if look.light {
        (Color::BLACK, Color::from_rgb8(0x23, 0x78, 0x93))
    } else {
        (
            Color::from_rgb8(0xd4, 0xd4, 0xd4),
            Color::from_rgb8(0x85, 0x85, 0x85),
        )
    };
    let lines = content.line_count();
    let numbered = lines <= MAX_NUMBERED_LINES;
    let digits = lines.to_string().len().max(3);
    let cell = text_width("0000000000", Role::MonoSm, None) / 10.0;
    let gutter_width = 16.0 + cell * digits as f32 + 10.0;
    let text_space = width - if numbered { gutter_width } else { 0.0 } - 30.0;
    let columns = (text_space / cell).floor().max(8.0) as usize;
    let mut editor = text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .placeholder(placeholder)
        .on_action(on_action)
        .font(super::fonts::mono())
        .size(AREA_SIZE)
        .line_height(LineHeight::Absolute(20.0.into()))
        .wrapping(Wrapping::Glyph)
        .padding(Padding {
            top: SP2,
            bottom: SP2,
            left: 14.0,
            right: SP4,
        });
    editor = if numbered {
        editor.min_height(height - 2.0 - 2.0 * SP2)
    } else {
        editor.height(Length::Fixed(height))
    };
    let editor = editor
        .highlight_with::<JsonColors>(look.light, |color, _| Format {
            color: Some(*color),
            font: None,
        })
        .style(move |_, _| text_editor::Style {
            background: Background::Color(paper),
            border: Border::default(),
            placeholder: look.p.text3,
            value: ink,
            selection: alpha(look.p.accent, 35.0),
        });
    let body: Element<'a, M> = if numbered {
        let mut numbers = column![].width(Length::Fixed(gutter_width));
        for (index, line) in content.lines().enumerate() {
            let rows = line.text.chars().count().div_ceil(columns).max(1);
            numbers = numbers.push(
                container(
                    text((index + 1).to_string())
                        .font(super::fonts::mono())
                        .size(AREA_SIZE)
                        .line_height(LineHeight::Absolute(20.0.into()))
                        .color(alpha(gutter, 55.0)),
                )
                .height(Length::Fixed(20.0 * rows as f32))
                .width(Length::Fill)
                .align_right(Length::Fill),
            );
        }
        let numbers = container(numbers).padding(Padding {
            top: SP2,
            right: 10.0,
            ..Padding::ZERO
        });
        scrollable(row![numbers, editor])
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(6).scroller_width(6),
            ))
            .height(Length::Fixed(height))
            .into()
    } else {
        editor.into()
    };
    container(body)
        .height(Length::Fixed(height))
        .width(Length::Fill)
        .padding(1)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(paper)),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}
