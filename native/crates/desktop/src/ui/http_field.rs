//! Borderless inputs of the HTTP workspace: the address pill, table cells and the text areas,
//! with `{{variables}}` coloured and disabled rows struck through.

use super::look::{alpha, Look};
use super::tokens::*;
use super::typo::{text_width, Role};
use iced::alignment::Vertical;
use iced::widget::text::{LineHeight, Rich, Span, Wrapping};
use iced::widget::{container, mouse_area, responsive, stack, text_editor, text_input};
use iced::{Background, Border, Color, Element, Font, Length, Padding};

/// The parts of `value`: each `{{variable}}` with whether `known` holds its name, and the rest.
pub fn variable_parts(value: &str, known: &[String]) -> Vec<(String, Option<bool>)> {
    let mut parts = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find("{{") {
        let (before, tail) = rest.split_at(start);
        let Some(end) = tail.find("}}") else {
            break;
        };
        let (token, after) = tail.split_at(end.saturating_add(2));
        if !before.is_empty() {
            parts.push((before.to_owned(), None));
        }
        let name = token.trim_start_matches("{{").trim_end_matches("}}").trim();
        parts.push((
            token.to_owned(),
            Some(known.iter().any(|known| known == name)),
        ));
        rest = after;
    }
    if !rest.is_empty() {
        parts.push((rest.to_owned(), None));
    }
    parts
}

/// How one table cell looks and behaves.
#[derive(Debug, Clone, Copy, Default)]
pub struct CellStyle {
    /// Mono face: keys and values.
    pub mono: bool,
    /// The row is switched off: faded and struck through.
    pub off: bool,
    /// Hidden characters.
    pub secure: bool,
    /// Sits in the middle of a group instead of a table row.
    pub framed: bool,
}

fn metrics(mono: bool) -> (f32, f32, Font) {
    let (size, line, font) = if mono {
        Role::MonoSm.metrics()
    } else {
        Role::Secondary.metrics()
    };
    (size, line, font)
}

type OnInput<'a, M> = Box<dyn Fn(String) -> M + 'a>;

fn input<'a, M: Clone + 'a>(
    placeholder: &str,
    value: &str,
    (size, line, font): (f32, f32, Font),
    (height, side): (f32, f32),
    (paint, background): ((Color, Color, Color), (Color, Color)),
    secure: bool,
    (on_input, on_submit): (Option<OnInput<'a, M>>, Option<M>),
) -> text_input::TextInput<'a, M> {
    let (value_color, faint, selection) = paint;
    let (rest, focused) = background;
    let vertical = ((height - line) / 2.0).max(0.0);
    let mut input = text_input(placeholder, value)
        .size(size)
        .font(font)
        .line_height(LineHeight::Absolute(line.into()))
        .secure(secure)
        .padding(Padding::from([vertical, side]))
        .width(Length::Fill)
        .style(move |_, status| text_input::Style {
            background: Background::Color(match status {
                text_input::Status::Focused { .. } => focused,
                _ => rest,
            }),
            border: Border {
                radius: R_BADGE.into(),
                ..Border::default()
            },
            icon: faint,
            placeholder: faint,
            value: value_color,
            selection,
        });
    if let Some(on_input) = on_input {
        input = input.on_input(on_input);
    }
    if let Some(message) = on_submit {
        input = input.on_submit(message);
    }
    input
}

/// Coloured words drawn over an input, only while the whole value fits and so does not scroll.
fn overlay<'a, M: 'a>(
    spans: Vec<(String, Color, Option<Color>, bool)>,
    (size, line, font): (f32, f32, Font),
    height: f32,
    side: f32,
) -> Element<'a, M> {
    responsive(move |room| {
        let whole: String = spans.iter().map(|span| span.0.as_str()).collect();
        let role = if size > 12.0 {
            Role::Mono
        } else {
            Role::MonoSm
        };
        // Struck text is clipped with its input; coloured words are left out once it scrolls.
        let struck = spans.iter().any(|span| span.3);
        if !struck && text_width(&whole, role, Some(font)) > room.width - side * 2.0 {
            return iced::widget::Space::new().into();
        }
        let spans: Vec<Span<'static, ()>> = spans
            .iter()
            .map(|(text, color, ground, struck)| {
                let mut span = Span::new(text.clone()).color(*color).strikethrough(*struck);
                if let Some(ground) = ground {
                    span = span.background(*ground).border(Border {
                        radius: 3.0.into(),
                        ..Border::default()
                    });
                }
                span
            })
            .collect();
        container(
            Rich::with_spans(spans)
                .size(size)
                .font(font)
                .line_height(LineHeight::Absolute(line.into()))
                .wrapping(Wrapping::None),
        )
        .height(Length::Fixed(height))
        .width(Length::Fill)
        .clip(true)
        .padding(Padding::from([0.0, side]))
        .align_y(Vertical::Center)
        .into()
    })
    .height(Length::Fixed(height))
    .into()
}

fn spans(
    look: &Look,
    parts: &[(String, Option<bool>)],
    plain: Color,
    struck: bool,
) -> Vec<(String, Color, Option<Color>, bool)> {
    parts
        .iter()
        .map(|(text, variable)| match variable {
            Some(known) if !struck => {
                let color = if *known { look.accent_ink } else { look.p.err };
                (text.clone(), color, Some(alpha(color, 12.0)), false)
            }
            _ => (text.clone(), plain, None, struck),
        })
        .collect()
}

/// A cell whose words are longer than its column stands cut with "…" and shows them whole in a
/// tooltip; a press swaps the input in. A value that fits is the input itself.
pub fn fitted_cell<'a, M: Clone + 'a>(
    look: &Look,
    value: String,
    style: CellStyle,
    on_edit: M,
    input: impl Fn() -> Element<'a, M> + 'a,
) -> Element<'a, M> {
    let look = *look;
    let (size, line, font) = metrics(style.mono);
    let role = if size > 12.0 {
        Role::Mono
    } else {
        Role::MonoSm
    };
    responsive(move |room| {
        let room = room.width - SP1 * 2.0;
        if style.secure || text_width(&value, role, Some(font)) <= room {
            return input();
        }
        let ink = if style.off { look.p.text3 } else { look.p.text };
        let cut = iced::widget::text(super::typo::fit_width(&value, room, role, Some(font)))
            .size(size)
            .font(font)
            .line_height(LineHeight::Absolute(line.into()))
            .color(ink)
            .wrapping(Wrapping::None);
        let face = mouse_area(
            container(cut)
                .width(Length::Fill)
                .height(Length::Fixed(28.0))
                .padding(Padding::from([0.0, SP1]))
                .align_y(Vertical::Center),
        )
        .on_press(on_edit.clone())
        .interaction(iced::mouse::Interaction::Text);
        super::button::tip_on(&look, face, value.clone())
    })
    .height(Length::Fixed(28.0))
    .into()
}

/// A table or form cell: no box at rest, a soft fill while it has the focus.
pub fn cell<'a, M: Clone + 'a>(
    look: &Look,
    placeholder: &str,
    value: &str,
    known: &[String],
    style: CellStyle,
    on_input: Option<Box<dyn Fn(String) -> M + 'a>>,
) -> Element<'a, M> {
    cell_with_id(look, placeholder, value, known, style, on_input, None)
}

/// [`cell`] with a name the caller can give the focus to.
pub fn cell_with_id<'a, M: Clone + 'a>(
    look: &Look,
    placeholder: &str,
    value: &str,
    known: &[String],
    style: CellStyle,
    on_input: Option<Box<dyn Fn(String) -> M + 'a>>,
    id: Option<String>,
) -> Element<'a, M> {
    let face = metrics(style.mono);
    let height = 28.0;
    let side = SP1;
    let parts = variable_parts(value, known);
    let has_variable = parts.iter().any(|part| part.1.is_some());
    // A strike line does not follow right to left runs, so those are only faded.
    let right_to_left = value
        .chars()
        .any(|c| ('\u{0590}'..='\u{08ff}').contains(&c));
    let dressed =
        !style.secure && !value.is_empty() && !right_to_left && (style.off || has_variable);
    let ink = if style.off {
        look.p.text3
    } else if style.mono {
        look.p.text
    } else {
        look.p.text2
    };
    let input = input(
        placeholder,
        value,
        face,
        (height, side),
        (
            (ink, look.p.text3, alpha(look.p.accent, 35.0)),
            (Color::TRANSPARENT, look.hover),
        ),
        style.secure,
        (on_input, None),
    );
    let input = match id {
        Some(id) => input.id(iced::widget::Id::from(id)),
        None => input,
    };
    let painted = if dressed {
        spans(look, &parts, ink, style.off)
    } else {
        Vec::new()
    };
    // Always a stack: swapping widgets while a variable is typed would drop the focus.
    stack![input, overlay(painted, face, height, side)].into()
}

/// A page title that can be typed over: the weight of the title, not of a table cell.
pub fn title<'a, M: Clone + 'a>(
    look: &Look,
    placeholder: &str,
    value: &str,
    on_input: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    input(
        placeholder,
        value,
        Role::SectionTitle.metrics(),
        (28.0, 4.0),
        (
            (look.p.text, look.p.text3, alpha(look.p.accent, 35.0)),
            (Color::TRANSPARENT, look.hover),
        ),
        false,
        (Some(Box::new(on_input)), None),
    )
    .into()
}

/// The address field: a recessed pill, variables coloured green when they are defined.
pub fn address<'a, M: Clone + 'a>(
    look: &Look,
    placeholder: &str,
    value: &str,
    known: &[String],
    on_input: impl Fn(String) -> M + 'a,
    on_submit: M,
) -> Element<'a, M> {
    let face = Role::Mono.metrics();
    let (height, side) = (34.0, 14.0);
    let parts = variable_parts(value, known);
    let has_variable = parts.iter().any(|part| part.1.is_some());
    let (well, ring, focus) = (look.p.well, look.line_strong, look.focus);
    let (ink, faint) = (look.p.text, look.p.text3);
    let selection = alpha(look.p.accent, 35.0);
    // The input draws the pill itself, so the ring can show that it has the focus.
    let input = input(
        placeholder,
        value,
        face,
        (height, side),
        ((ink, faint, selection), (well, well)),
        false,
        (Some(Box::new(on_input)), Some(on_submit)),
    )
    .style(move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(well),
            border: Border {
                color: if focused { focus } else { ring },
                width: if focused { 2.0 } else { 1.0 },
                radius: R_PILL.into(),
            },
            icon: faint,
            placeholder: faint,
            value: ink,
            selection,
        }
    });
    let painted = if has_variable {
        spans(look, &parts, look.p.text, false)
    } else {
        Vec::new()
    };
    container(stack![input, overlay(painted, face, height, side)])
        .height(Length::Fixed(height))
        .width(Length::Fill)
        .into()
}

/// A multi-line mono editor with no frame of its own: it sits in the pane's well.
pub fn area<'a, M: Clone + 'a>(
    look: &Look,
    placeholder: &'static str,
    content: &'a text_editor::Content,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: Length,
) -> Element<'a, M> {
    let look = *look;
    let (size, line, font) = Role::MonoSm.metrics();
    let height = match height {
        Length::Fixed(value) => value,
        _ => 240.0,
    };
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .placeholder(placeholder)
        .on_action(on_action)
        .font(font)
        .size(size)
        .line_height(LineHeight::Absolute((line + 4.0).into()))
        .min_height(height)
        .padding(Padding::from([10.0, SP3]))
        .style(move |_, _| text_editor::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: look.p.text3,
            value: look.p.text,
            selection: alpha(look.p.accent, 35.0),
        })
        .into()
}
