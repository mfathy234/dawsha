//! The thread's quiet rows: tool calls, folded runs, day breaks, cards under a tool, find's bar and the way back to
//! the latest row.

use super::icons::Icon;
use super::look::{Ink, Look};
use super::{icon_ink, tokens, typo::Role, Tone};
use iced::alignment::Alignment;
use iced::widget::{button, container, row, Column, Row, Space};
use iced::{Element, Length};

const TOOL_HEIGHT: f32 = 26.0;
const BUBBLE_WIDTH: f32 = 547.0;
const COLUMN_WIDTH: f32 = 720.0;
/// The widest the column gets, in a pane that has the room.
const COLUMN_WIDEST: f32 = 960.0;
/// The share of a wide pane the column takes.
const COLUMN_SHARE: f32 = 0.62;
const MARK_SIDE: f32 = 18.0;
const MENU_WIDTH: f32 = 168.0;
/// The icon, the gaps and the padding around the words of a menu entry.
const MENU_EDGES: f32 = 64.0;

/// What a tool row reads.
pub struct ToolLine {
    pub icon: Icon,
    pub ink: Ink,
    pub verb: String,
    pub target: String,
    /// Commands and paths are in the mono face; a description is not.
    pub mono: bool,
    pub added: u64,
    pub removed: u64,
    /// "12 passed", "failed" and the like.
    pub note: Option<(String, Ink)>,
    /// The state of the background work the call started.
    pub badge: Option<(&'static str, Tone)>,
    /// Find's current match is in this call.
    pub found: bool,
}

/// A 26 px row that lights up under the pointer, its words starting where the reply's do.
pub fn tool_line<'a, M: Clone + 'a>(look: &Look, line: ToolLine, on_press: M) -> Element<'a, M> {
    let role = if line.mono { Role::MonoSm } else { Role::Body };
    let ink = if line.mono { Ink::Text2 } else { Ink::Text };
    let mut body = row![
        icon_ink(look, line.icon, tokens::ICON_MD, line.ink),
        super::line(look, Role::Body, Ink::Text2, line.verb),
        container(super::fill_line(look, role, ink, super::ltr(&line.target))).width(Length::Fill),
    ]
    .spacing(tokens::SP2)
    .align_y(Alignment::Center);
    if line.added > 0 {
        let added = format!("+{}", line.added);
        body = body.push(super::line(look, Role::MonoSm, Ink::Done, added));
    }
    if line.removed > 0 {
        let removed = format!("-{}", line.removed);
        body = body.push(super::line(look, Role::MonoSm, Ink::Danger, removed));
    }
    if let Some((note, ink)) = line.note {
        body = body.push(super::line(look, Role::Caption, ink, note));
    }
    if let Some((words, tone)) = line.badge {
        body = body.push(super::chip(look, tone, words).size(super::ChipSize::Sm));
    }
    quiet_row(look, body, line.found, on_press)
}

/// The one line of a folded run of reads and searches.
pub fn group_line<'a, M: Clone + 'a>(
    look: &Look,
    label: String,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let chevron = if open {
        super::icons::CHEVRON_DOWN
    } else {
        super::icons::CHEVRON_RIGHT
    };
    let body = row![
        icon_ink(look, chevron, tokens::ICON_MD, Ink::Text3),
        super::line(look, Role::Body, Ink::Text2, label),
    ]
    .spacing(tokens::SP2)
    .align_y(Alignment::Center);
    quiet_row(look, body, false, on_press)
}

fn quiet_row<'a, M: Clone + 'a>(
    look: &Look,
    body: Row<'a, M>,
    found: bool,
    on_press: M,
) -> Element<'a, M> {
    let hover = look.hover;
    let mark = iced::Color {
        a: 0.3,
        ..look.p.needs
    };
    let face = container(body)
        .width(Length::Fill)
        .center_y(Length::Fixed(TOOL_HEIGHT))
        .padding([0.0, tokens::SP2]);
    super::press::press(face)
        .row()
        .ring(tokens::R_CONTROL)
        .padding(0)
        .width(Length::Fill)
        .on_press(on_press)
        .style(move |_, status| button::Style {
            background: match status {
                button::Status::Hovered | button::Status::Pressed => Some(hover.into()),
                _ => found.then(|| mark.into()),
            },
            border: iced::border::rounded(tokens::R_CONTROL),
            ..button::Style::default()
        })
        .into()
}

/// A quiet link inside the thread, such as "Show 12 more lines".
pub fn text_link<'a, M: Clone + 'a>(look: &Look, label: String, on_press: M) -> Element<'a, M> {
    text_action(look, label, Some(on_press))
}

/// The same link for an action that may not be on offer now.
pub fn text_action<'a, M: Clone + 'a>(
    look: &Look,
    label: impl iced::widget::text::IntoFragment<'a>,
    on_press: Option<M>,
) -> Element<'a, M> {
    let (plain, strong, off) = (look.p.text2, look.p.text, look.p.text3);
    super::press::press(
        iced::widget::text(label)
            .size(tokens::FS1)
            .font(super::fonts::ui()),
    )
    .hug()
    .padding(0)
    .on_press_maybe(on_press)
    .style(move |_, status| button::Style {
        text_color: match status {
            button::Status::Hovered => strong,
            button::Status::Disabled => off,
            _ => plain,
        },
        ..button::Style::default()
    })
    .into()
}

/// A day's name between two hairlines.
pub fn day_line<'a, M: 'static>(look: &Look, label: String) -> Element<'a, M> {
    row![
        super::chat_text::rule(look),
        super::line(look, Role::Caption, Ink::Text3, label),
        super::chat_text::rule(look),
    ]
    .spacing(tokens::SP3)
    .padding([tokens::SP2, 0.0])
    .align_y(Alignment::Center)
    .into()
}

/// A filled block on the thread's surface: a checklist, chosen answers or a plan.
pub fn thread_block<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let surface = look.p.surface;
    container(content)
        .width(Length::Fill)
        .padding([tokens::SP2, tokens::SP3])
        .style(move |_| container::Style {
            background: Some(surface.into()),
            border: iced::border::rounded(tokens::R_CONTROL),
            ..container::Style::default()
        })
        .into()
}

/// A checklist, one task to a line; each state is shown by its mark and its ink.
pub fn checklist<'a, M: 'a>(look: &Look, items: &[(u8, String)]) -> Element<'a, M> {
    let mut list = Column::new().spacing(2);
    for (state, text) in items {
        let (mark, ink, mark_ink) = match state {
            2 => (super::icons::CHECK, Ink::Text3, Ink::Done),
            1 => (super::icons::CHEVRON_RIGHT, Ink::Text, Ink::Accent),
            _ => (super::icons::CIRCLE, Ink::Text2, Ink::Text3),
        };
        let words = super::tc(look, Role::Body, ink, text.clone()).width(Length::Fill);
        list = list.push(
            row![icon_ink(look, mark, tokens::ICON_SM, mark_ink), words]
                .spacing(tokens::SP2)
                .align_y(Alignment::Center),
        );
    }
    thread_block(look, list)
}

/// The pill over the foot of the thread that goes back to the newest row.
pub fn latest_pill<'a, M: Clone + 'a>(look: &Look, on_press: M) -> Element<'a, M> {
    let look = *look;
    let pill = super::press::press(
        iced::widget::text("Jump to latest")
            .size(tokens::FS2)
            .font(super::fonts::ui()),
    )
    .hug()
    .padding([4.0, tokens::SP4])
    .on_press(on_press)
    .style(move |_, _| button::Style {
        background: Some(look.p.pop.into()),
        text_color: look.p.text,
        border: iced::border::rounded(tokens::R_PILL),
        shadow: iced::Shadow {
            color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.25),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..button::Style::default()
    });
    let placed = container(pill)
        .center_x(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(tokens::SP3);
    super::enter::enter(placed, super::motion::ARRIVE_RISE, super::motion::PILL).into()
}

/// Ctrl+F's bar in the top right corner of the thread.
pub fn find_bar<'a, M: Clone + 'a>(
    look: &Look,
    input: impl Into<Element<'a, M>>,
    count: String,
    (previous, next, close): (M, M, M),
) -> Element<'a, M> {
    find_bar_with(
        look,
        input,
        count,
        56.0,
        Vec::new(),
        (previous, next, close),
    )
}

/// The same bar with controls of its own between the count and the arrows.
pub fn find_bar_with<'a, M: Clone + 'a>(
    look: &Look,
    input: impl Into<Element<'a, M>>,
    count: String,
    count_width: f32,
    toggles: Vec<Element<'a, M>>,
    (previous, next, close): (M, M, M),
) -> Element<'a, M> {
    let look = *look;
    let step = |icon, tip, message| {
        super::icon_btn(&look, icon, tip, super::IconSize::Sm, false, Some(message))
    };
    let counted = row![
        container(input).width(Length::Fixed(180.0)),
        container(super::line(&look, Role::Caption, Ink::Text3, count))
            .width(Length::Fixed(count_width))
            .center_x(Length::Fixed(count_width)),
    ]
    .spacing(tokens::SP1)
    .align_y(Alignment::Center);
    let bar = row![
        counted,
        Row::with_children(toggles).spacing(tokens::SP1),
        step(
            super::icons::CHEVRON_UP,
            "Previous match (Shift+Enter)",
            previous
        ),
        step(super::icons::CHEVRON_DOWN, "Next match (Enter)", next),
        step(super::icons::CLOSE, "Close find (Esc)", close),
    ]
    .spacing(tokens::SP1)
    .align_y(Alignment::Center);
    let card = container(bar)
        .padding(tokens::SP1)
        .style(move |_| container::Style {
            background: Some(look.p.pop.into()),
            border: iced::Border {
                color: look.line,
                width: 1.0,
                radius: tokens::R_CONTROL.into(),
            },
            ..container::Style::default()
        });
    row![Space::new().width(Length::Fill), card]
        .padding([tokens::SP2, tokens::SP4])
        .into()
}

/// What the person wrote: a raised bubble with no edge, at most three quarters of the thread.
pub fn bubble<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let raised = if look.light {
        look.fill_neutral
    } else {
        look.p.raised
    };
    container(content)
        .max_width(BUBBLE_WIDTH)
        .padding([tokens::SP2, tokens::SP3])
        .style(move |_| container::Style {
            background: Some(raised.into()),
            border: iced::border::rounded(tokens::R_CARD),
            ..container::Style::default()
        })
        .into()
}

/// A drawn diagram at this width, keeping its shape.
pub fn picture<'a, M: 'a>(handle: iced::widget::svg::Handle, width: f32) -> Element<'a, M> {
    iced::widget::svg(handle)
        .width(Length::Fixed(width))
        .height(Length::Shrink)
        .into()
}

/// The width of the thread's column in a pane this wide: 720 px, more in a wide pane, less in a narrow one.
pub fn column_width(pane: f32) -> f32 {
    let widest = (pane * COLUMN_SHARE).clamp(COLUMN_WIDTH, COLUMN_WIDEST);
    widest.min(pane - tokens::SP6 * 2.0).max(0.0)
}

/// The thread's column: centred, clear of the pane's edges.
fn column<'a, M: 'a>(pane: f32, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(container(content).max_width(column_width(pane)))
        .center_x(Length::Fill)
        .padding([0.0, tokens::SP6])
        .into()
}

/// The thread's column, a tool row's padding wider on each side so its icon starts where the words around it do.
pub fn thread_column<'a, M: 'a>(pane: f32, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(container(content).max_width(column_width(pane) + tokens::SP2 * 2.0))
        .center_x(Length::Fill)
        .padding([0.0, tokens::SP6 - tokens::SP2])
        .into()
}

/// What stands in the thread's column but is not a tool row.
pub fn inset<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content).padding([0.0, tokens::SP2]).into()
}

/// An agent's lettered mark and name, over its message.
pub fn who<'a, M: 'a>(
    look: &Look,
    letter: &'a str,
    (bg, fg): (iced::Color, iced::Color),
    name: String,
) -> Element<'a, M> {
    row![
        super::mark(look, letter, bg, fg, MARK_SIDE),
        super::line(look, Role::Secondary, Ink::Text2, name),
    ]
    .spacing(tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

/// The same column for what stands above and below the thread, whose scrollbar takes room at the edge.
pub fn column_beside_bar<'a, M: 'a>(
    pane: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    container(column(pane, content))
        .padding(iced::Padding::ZERO.right(super::layout::LIST_BAR_ROOM))
        .into()
}

/// The one-row menu of a selection.
pub fn selection_menu<'a, M: Clone + 'a>(
    look: &Look,
    label: &str,
    hint: Option<String>,
    on_press: M,
) -> Element<'a, M> {
    selection_menu_of(
        look,
        vec![(super::icons::COPY, label.to_owned(), hint, on_press)],
    )
}

/// The selection's menu with several entries: icon, words, shortcut and what it sends.
pub fn selection_menu_of<'a, M: Clone + 'a>(
    look: &Look,
    entries: Vec<(super::icons::Icon, String, Option<String>, M)>,
) -> Element<'a, M> {
    // Wide enough for the longest entry: its icon, its words and its shortcut.
    let entries: Vec<_> = entries
        .into_iter()
        .map(|(icon, label, hint, press)| {
            (
                icon,
                label,
                hint.map(|hint| crate::shortcuts::shown(&hint)),
                press,
            )
        })
        .collect();
    let width = entries
        .iter()
        .map(|(_, label, hint, _)| {
            let hint = hint.as_deref().map_or(0.0, |hint| {
                super::text_width(hint, super::Role::Secondary, None) + super::tokens::SP4
            });
            super::text_width(label, super::Role::Label, None) + hint + MENU_EDGES
        })
        .fold(MENU_WIDTH, f32::max);
    let rows = entries.into_iter().map(|(icon, label, hint, press)| {
        super::menu::menu_row(
            look,
            super::Lead::Icon(icon),
            label,
            hint,
            false,
            Some(press),
        )
    });
    let row = iced::widget::Column::with_children(rows);
    let style = super::card::card_style(look);
    let pop = look.p.pop;
    super::focus::layer(iced::widget::opaque(
        iced::widget::container(row)
            .width(Length::Fixed(width))
            .padding(super::tokens::SP1)
            .style(move |_| iced::widget::container::Style {
                background: Some(pop.into()),
                ..style
            }),
    ))
}
