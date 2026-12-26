//! The pieces of diagrams: the ground they stand on, their cards, the rows of the simple editor and the text with its
//! line numbers.

use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{tc, Role};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::text::{LineHeight, Wrapping};
use iced::widget::{button, column, container, row, scrollable, stack, svg, text_editor, Space};
use iced::{keyboard, Background, Border, Color, Element, Length, Padding};

/// The height of one line of diagram text.
pub const LINE: f32 = 20.0;
const GUTTER: f32 = 38.0;
const CHAR: f32 = 7.3;
const TOP: f32 = 12.0;
const AROUND: f32 = 24.0;
const DIMMED: f32 = 0.4;

fn filled(fill: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: R_TILE.into(),
            ..Border::default()
        },
        ..Default::default()
    }
}

/// A picture that fills the width, in its own shape, never larger than it was drawn nor taller than `most`.
pub fn picture<'a, M: 'a>(
    handle: svg::Handle,
    (width, high): (f32, f32),
    most: f32,
) -> Element<'a, M> {
    let scale = (most / high).min(1.0);
    container(svg(handle).width(Length::Fill).height(Length::Shrink))
        .max_width(width * scale)
        .into()
}

/// The ground of a diagram in a note; a press on it sends `press`.
pub fn ground<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let face = container(content)
        .width(Length::Fill)
        .padding(Padding::from([18.0, 16.0]))
        .align_x(iced::alignment::Horizontal::Center)
        .style(move |_| filled(look.p.well));
    match press {
        Some(press) => super::press::press(face)
            .width(Length::Fill)
            .padding(0)
            .ring(R_TILE)
            .on_press(press)
            .style(|_, _| button::Style::default())
            .into(),
        None => face.into(),
    }
}

/// A card of the "Add a diagram" chooser: a small drawing over the kind's name and what it is for.
pub fn tile<'a, M: Clone + 'a>(
    look: &Look,
    preview: Element<'a, M>,
    name: &'static str,
    line: &'static str,
    press: M,
) -> Element<'a, M> {
    let look = *look;
    let face = column![
        container(preview)
            .width(Length::Fill)
            .height(190.0)
            .center_x(Length::Fill)
            .center_y(190.0)
            .clip(true),
        Space::new().height(SP3),
        tc(&look, Role::SectionTitle, Ink::Text, name),
        tc(&look, Role::Secondary, Ink::Text3, line),
    ];
    super::press::press(face)
        .width(Length::Fill)
        .height(Length::Fixed(288.0))
        .padding(Padding::from([14.0, 14.0]))
        .ring(R_TILE)
        .on_press(press)
        .style(move |_, status| {
            let fill = match status {
                button::Status::Hovered | button::Status::Pressed => look.p.raised,
                _ => look.p.well,
            };
            button::Style {
                background: Some(Background::Color(fill)),
                text_color: look.p.text,
                border: Border {
                    radius: R_TILE.into(),
                    ..Border::default()
                },
                ..Default::default()
            }
        })
        .into()
}

/// One message or step of the simple editor.
pub fn row_card<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = look.p.well;
    container(content)
        .width(Length::Fill)
        .padding(SP2)
        .style(move |_| filled(fill))
        .into()
}

/// The editor's drawing at a fixed size, centred on its ground and scrolling both ways; dimmed while it is old.
pub fn stage<'a, M: 'a>(
    look: &Look,
    drawing: Option<(svg::Handle, f32, f32)>,
    old: bool,
    room: (f32, f32),
) -> Element<'a, M> {
    let fill = look.p.well;
    let inside: Element<'a, M> = match drawing {
        Some((handle, wide, high)) => container(
            svg(handle)
                .width(wide)
                .height(high)
                .opacity(if old { DIMMED } else { 1.0 }),
        )
        .center_x((wide + AROUND * 2.0).max(room.0))
        .center_y((high + AROUND * 2.0).max(room.1))
        .into(),
        None => Space::new().into(),
    };
    let area = scrollable(inside).direction(Direction::Both {
        vertical: Scrollbar::new().width(6).scroller_width(6),
        horizontal: Scrollbar::new().width(6).scroller_width(6),
    });
    container(super::layout::themed(look, area))
        .width(room.0)
        .height(room.1)
        .clip(true)
        .style(move |_| filled(fill))
        .into()
}

/// What the text pane shows.
pub struct Code<'a, M> {
    pub content: &'a text_editor::Content,
    /// The line that is wrong, counted from 1.
    pub bad: Option<usize>,
    pub id: &'static str,
    pub width: f32,
    pub height: f32,
    pub escape: M,
}

fn numbers<'a, M: 'a>(look: &Look, lines: usize, bad: Option<usize>) -> Element<'a, M> {
    let numbers = (1..=lines).map(|n| {
        let ink = if bad == Some(n) {
            Ink::Danger
        } else {
            Ink::Text3
        };
        container(tc(look, Role::MonoSm, ink, n.to_string()))
            .height(LINE)
            .width(Length::Fill)
            .align_right(Length::Fill)
            .into()
    });
    container(column(numbers.collect::<Vec<Element<'a, M>>>()))
        .width(GUTTER)
        .padding(Padding {
            top: TOP,
            right: 10.0,
            ..Padding::ZERO
        })
        .into()
}

/// Diagram text with line numbers, the wrong line marked. Lines are never wrapped, so the numbers stay true.
pub fn code<'a, M: Clone + 'a>(
    look: &Look,
    code: Code<'a, M>,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let lines = code.content.line_count().max(1);
    let longest = code
        .content
        .lines()
        .map(|line| line.text.chars().count())
        .max()
        .unwrap_or_default();
    let wide = (longest as f32 * CHAR + 24.0).max(code.width - GUTTER);
    let high = (lines as f32 * LINE + TOP * 2.0).max(code.height);
    let mark: Element<'a, M> = match code.bad {
        Some(line) => column![
            Space::new().height(TOP + (line.saturating_sub(1)) as f32 * LINE),
            container(Space::new())
                .width(Length::Fill)
                .height(LINE)
                .style(move |_| container::Style {
                    background: Some(Background::Color(look.danger_soft)),
                    ..Default::default()
                })
        ]
        .into(),
        None => Space::new().into(),
    };
    let escape = code.escape;
    let editor = text_editor(code.content)
        .on_action(on_action)
        .font(super::fonts::mono())
        .size(FS1)
        .line_height(LineHeight::Absolute(LINE.into()))
        .wrapping(Wrapping::None)
        .width(wide)
        .height(high)
        .padding(Padding {
            top: TOP,
            bottom: TOP,
            left: 0.0,
            right: TOP,
        })
        .key_binding(move |press| {
            let leaves = matches!(press.status, text_editor::Status::Focused { .. })
                && press.key == keyboard::Key::Named(keyboard::key::Named::Escape);
            if leaves {
                Some(text_editor::Binding::Custom(escape.clone()))
            } else {
                text_editor::Binding::from_key_press(press)
            }
        })
        .style(move |_, _| text_editor::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: look.p.text3,
            value: look.p.text,
            selection: super::look::alpha(look.p.accent, 35.0),
        });
    let marked = stack![
        container(mark).width(wide + GUTTER).height(high),
        row![numbers(&look, lines, code.bad), editor]
    ];
    let area = scrollable(marked)
        .id(iced::widget::Id::new(code.id))
        .direction(Direction::Both {
            vertical: Scrollbar::new().width(6).scroller_width(6),
            horizontal: Scrollbar::new().width(6).scroller_width(6),
        });
    container(super::layout::themed(&look, area))
        .width(code.width)
        .height(code.height)
        .clip(true)
        .style(move |_| filled(look.p.well))
        .into()
}
