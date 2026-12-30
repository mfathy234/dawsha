//! The parts of a data grid: header cells that sort and resize, 30 px cells with their pending
//! tints, the row-number gutter and the scrollbars of the synced panes.

pub use super::grid_scroll::{body_scroll, edge_scroll, follower};
use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{container, mouse_area, rich_text, row, span, Space};
use iced::{mouse, Background, Border, Color, Element, Length, Padding};

/// Height of the grid's header row.
pub const GRID_HEAD: f32 = 32.0;
/// Height of one grid row.
pub const GRID_ROW: f32 = 30.0;
/// Width of the row-number gutter.
pub const GRID_GUTTER: f32 = 52.0;
/// Width of the column of row actions.
pub const GRID_ACTIONS: f32 = 56.0;

fn fill(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// The header's own surface.
pub fn head_color(look: &Look) -> Color {
    super::look::mix(look.p.text, look.p.chrome, 5.0)
}

/// What a header cell shows.
pub struct HeadCell {
    /// Column name.
    pub name: String,
    /// Column type, empty when unknown.
    pub kind: String,
    /// Whether the column is part of the key.
    pub key: bool,
    /// Sorted: ascending or descending.
    pub sort: Option<bool>,
    /// Column width.
    pub width: f32,
}

/// A header cell: pressing it sorts, dragging its right edge resizes.
pub fn head_cell<'a, M: Clone + 'a>(
    look: &Look,
    head: HeadCell,
    on_sort: M,
    on_resize: M,
) -> Element<'a, M> {
    let mut words = row![].spacing(6).align_y(Vertical::Center);
    if head.key {
        words = words.push(
            line(look, Role::Caption, Ink::Accent, "key".to_owned()).font(super::fonts::ui_semi()),
        );
    }
    words = words
        .push(line(look, Role::Secondary, Ink::Text, head.name).font(super::fonts::ui_medium()));
    if !head.kind.is_empty() {
        words =
            words.push(line(look, Role::Caption, Ink::Text3, head.kind).font(super::fonts::mono()));
    }
    if let Some(ascending) = head.sort {
        let arrow = if ascending { "↑" } else { "↓" };
        words = words.push(line(look, Role::Secondary, Ink::Accent, arrow.to_owned()));
    }
    let bg = head_color(look);
    let edge = look.line;
    let label = mouse_area(
        container(words)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([0.0, 10.0]))
            .align_y(Vertical::Center)
            .clip(true),
    )
    .on_press(on_sort.clone())
    .interaction(mouse::Interaction::Pointer);
    let label = super::focus::stop(label)
        .kind(super::focus::Kind::Row)
        .press(move || vec![on_sort.clone()]);
    let grip = mouse_area(
        container(
            container(Space::new())
                .width(1)
                .height(Length::Fixed(16.0))
                .style(move |_| fill(edge)),
        )
        .width(Length::Fixed(7.0))
        .height(Length::Fill)
        .align_y(Vertical::Center)
        .align_x(Horizontal::Right),
    )
    .on_press(on_resize)
    .interaction(mouse::Interaction::ResizingHorizontally);
    container(row![label, grip])
        .width(Length::Fixed(head.width))
        .height(Length::Fixed(GRID_HEAD))
        .style(move |_| fill(bg))
        .into()
}

/// An empty stretch of the header's surface.
pub fn head_gap<'a, M: 'a>(look: &Look, width: f32, corner: Corner) -> Element<'a, M> {
    let bg = head_color(look);
    let round = R_TILE - 1.0;
    let radius = match corner {
        Corner::Square => iced::border::Radius::default(),
        Corner::TopLeft => iced::border::Radius::default().top_left(round),
        Corner::TopRight => iced::border::Radius::default().top_right(round),
    };
    container(Space::new())
        .width(Length::Fixed(width))
        .height(Length::Fixed(GRID_HEAD))
        .style(move |_| container::Style {
            border: Border {
                radius,
                ..Border::default()
            },
            ..fill(bg)
        })
        .into()
}

/// Which corner of the grid's frame a piece of the header fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// Not at an edge.
    Square,
    /// The frame's top left.
    TopLeft,
    /// The frame's top right.
    TopRight,
}

/// The header's surface behind the scrolling header cells, as wide as the grid.
pub fn head_band<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let bg = head_color(look);
    container(content)
        .width(Length::Fill)
        .height(Length::Fixed(GRID_HEAD))
        .style(move |_| fill(bg))
        .into()
}

/// The pending state of a row or cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CellState {
    /// Holds an unsaved value.
    pub changed: bool,
    /// Belongs to a new row.
    pub fresh: bool,
    /// Belongs to a row that will be deleted.
    pub gone: bool,
    /// The save was refused for this row.
    pub bad: bool,
    /// The keyboard's cell.
    pub picked: bool,
    /// Under the pointer.
    pub hover: bool,
    /// Belongs to a row selected by its number.
    pub selected: bool,
}

fn tint(look: &Look, state: CellState) -> Color {
    if state.gone {
        look.danger_soft
    } else if state.changed {
        look.needs_soft
    } else if state.fresh || state.selected {
        look.accent_soft
    } else if state.hover {
        look.hover
    } else {
        Color::TRANSPARENT
    }
}

/// How a cell's text reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellText {
    /// A value.
    Value,
    /// A number, at the right edge.
    Number,
    /// NULL.
    Null,
    /// What the database will fill in.
    Placeholder,
}

/// What a cell's presses send.
pub struct CellPresses<M> {
    /// A click.
    pub pick: M,
    /// A double click.
    pub open: M,
    /// A right click.
    pub menu: M,
}

/// One 30 px cell. A click picks it, a double click opens it.
pub fn cell<'a, M: Clone + 'a>(
    look: &Look,
    text: String,
    kind: CellText,
    state: CellState,
    width: f32,
    presses: CellPresses<M>,
) -> Element<'a, M> {
    let ink = if state.gone || matches!(kind, CellText::Null | CellText::Placeholder) {
        Ink::Text3
    } else {
        Ink::Text
    };
    // A cell draws one line; the whole value is in the editor and the inspector.
    let shown: String = text
        .chars()
        .take(200)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    // Data stays in print: a 1 is not an l there.
    let base = line(look, Role::Secondary, ink, shown.clone())
        .font(super::typo::font_for(&shown, super::fonts::printed()));
    let content: Element<'a, M> = if state.gone {
        let color = look.ink(ink);
        rich_text([span::<(), iced::Font>(shown)
            .strikethrough(true)
            .color(color)])
        .size(Role::Secondary.metrics().0)
        .into()
    } else if kind == CellText::Null {
        base.font(iced::Font {
            style: iced::font::Style::Italic,
            ..super::fonts::printed()
        })
        .into()
    } else {
        base.into()
    };
    let align = if kind == CellText::Number {
        Horizontal::Right
    } else {
        Horizontal::Left
    };
    let bg = tint(look, state);
    let edge = if state.bad {
        look.p.err
    } else if state.picked {
        look.focus
    } else {
        Color::TRANSPARENT
    };
    // The colour of a whole row runs on without gaps; one marked cell keeps its round corners.
    let marked = state.bad || state.picked;
    let whole_row = !marked && !state.changed;
    mouse_area(
        container(content)
            .width(Length::Fixed(width))
            .height(Length::Fixed(GRID_ROW))
            .padding(Padding::from([0.0, 10.0]))
            .align_y(Vertical::Center)
            .align_x(align)
            .clip(true)
            .style(move |_| container::Style {
                border: Border {
                    color: edge,
                    width: if marked { 1.0 } else { 0.0 },
                    radius: if whole_row { 0.0 } else { R_BADGE }.into(),
                },
                ..fill(bg)
            }),
    )
    .on_press(presses.pick)
    .on_double_click(presses.open)
    .on_right_press(presses.menu)
    .into()
}

/// A fixed-height holder for a row's number or action.
pub fn side_cell<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    state: CellState,
    width: f32,
) -> Element<'a, M> {
    let bg = tint(look, state);
    container(content)
        .width(Length::Fixed(width))
        .height(Length::Fixed(GRID_ROW))
        .padding(Padding::from([0.0, 8.0]))
        .align_x(Horizontal::Right)
        .align_y(Vertical::Center)
        .style(move |_| fill(bg))
        .into()
}

/// The frame around a grid.
pub fn frame<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    // The room below keeps square rows clear of the round bottom corners.
    container(content)
        .padding(Padding {
            top: 1.0,
            right: 1.0,
            bottom: 7.0,
            left: 1.0,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style {
            border: Border {
                color: look.line,
                width: 1.0,
                radius: R_TILE.into(),
            },
            ..fill(look.p.well)
        })
        .into()
}

/// The panel that holds the pending-changes bar.
pub fn pending<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP2, SP3]))
        .style(move |_| container::Style {
            border: Border {
                color: look.line,
                width: 1.0,
                radius: R_TILE.into(),
            },
            ..fill(alpha(look.p.text, 3.0))
        })
        .into()
}

/// The tinted block that says a save was refused.
pub fn failed<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let bg = look.danger_soft;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP2, SP3]))
        .style(move |_| container::Style {
            border: Border {
                radius: R_TILE.into(),
                ..Border::default()
            },
            ..fill(bg)
        })
        .into()
}

/// A recessed block for SQL or a plan.
pub fn well<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let bg = look.p.well;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP2, SP3]))
        .style(move |_| container::Style {
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..fill(bg)
        })
        .into()
}
