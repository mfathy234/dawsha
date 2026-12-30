//! A table in a chat message: columns as wide as their words, in a box that scrolls sideways when it is too wide.

use super::chat_text::{gather, Ctx, PLAIN};
use super::look::Look;
use super::select_text::{Selecting, Words};
use super::{fonts, tokens, typo::Role};
use dawsha_chat::markdown::{Align, Inline, Table};
use iced::alignment::Horizontal;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{container, scrollable, Column, Row};
use iced::{Element, Length};

const CELL_MIN: f32 = 80.0;
const CELL_MAX: f32 = 360.0;
/// A column gives way to the table's width down to this, and wraps its words.
const CELL_SQUEEZED: f32 = 132.0;

pub(super) fn table<M: Clone + 'static>(ctx: &Ctx<'_, M>, table: &Table) -> Element<'static, M> {
    let widths = fitted(widths(table), ctx.room);
    let total: f32 = widths.iter().sum();
    let look = *ctx.look;
    let mut body = Column::new().width(Length::Fixed(total));
    body = body.push(line(ctx, table, &table.head, &widths, true));
    for cells in &table.rows {
        body = body.push(seam(ctx.look, total));
        body = body.push(line(ctx, table, cells, &widths, false));
    }
    let scroll = scrollable(body)
        .direction(Direction::Horizontal(
            Scrollbar::new().width(6).scroller_width(6),
        ))
        .style(move |theme, status| super::layout::scroll_style(&look, theme, status));
    container(scroll)
        .padding(1)
        .style(move |_| container::Style {
            border: iced::Border {
                color: look.line,
                width: 1.0,
                radius: tokens::R_CONTROL.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn seam<M: 'static>(look: &Look, width: f32) -> Element<'static, M> {
    container(super::chat_text::rule(look))
        .width(Length::Fixed(width))
        .into()
}

fn words(inline: &[Inline]) -> String {
    inline
        .iter()
        .map(|part| match part {
            Inline::Text(text) | Inline::Code(text) | Inline::Link { text, .. } => text.clone(),
            Inline::Bold(inner) | Inline::Italic(inner) => words(inner),
        })
        .collect()
}

fn right_to_left(text: &str) -> bool {
    let first = text.chars().find(|c| c.is_alphabetic());
    first.is_some_and(|c| matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FEFC}'))
}

fn widths(table: &Table) -> Vec<f32> {
    let measure = |cell: &[Inline]| super::text_width(&words(cell), Role::Label, None);
    (0..table.align.len())
        .map(|column| {
            let head = table.head.get(column).map_or(0.0, |cell| measure(cell));
            let widest = table
                .rows
                .iter()
                .filter_map(|row| row.get(column))
                .map(|cell| measure(cell))
                .fold(CELL_MIN - tokens::SP3 * 2.0, f32::max);
            widest.max(head).ceil() + tokens::SP3 * 2.0 + 2.0
        })
        .collect()
}

/// Columns as wide as their words while the table fits; the widest give way first when it does not.
fn fitted(widths: Vec<f32>, room: f32) -> Vec<f32> {
    let capped = |cap: f32| widths.iter().map(|w| w.min(cap)).collect::<Vec<_>>();
    let room = room - 2.0;
    if !room.is_finite() {
        return capped(CELL_MAX);
    }
    if widths.iter().sum::<f32>() <= room {
        return widths;
    }
    let mut sorted = widths.clone();
    sorted.sort_by(f32::total_cmp);
    let mut left = room;
    let mut cap = CELL_SQUEEZED;
    for (at, width) in sorted.iter().enumerate() {
        let share = left / (sorted.len() - at) as f32;
        if *width > share {
            cap = share.floor().max(CELL_SQUEEZED);
            break;
        }
        left -= width;
    }
    capped(cap)
}

fn line<M: Clone + 'static>(
    ctx: &Ctx<'_, M>,
    table: &Table,
    cells: &[Vec<Inline>],
    widths: &[f32],
    head: bool,
) -> Element<'static, M> {
    let mut out = Row::new();
    let font = if head {
        fonts::printed_medium()
    } else {
        fonts::printed()
    };
    for (column, cell) in cells.iter().enumerate() {
        let mut spans = Vec::new();
        gather(ctx, cell, PLAIN, font, &mut spans);
        // A right to left cell starts at its right. The words shrink to their width and the box places them, because
        // aligning right to left text inside the text itself draws it outside the cell.
        let align = match table.align.get(column) {
            Some(Align::Center) => Horizontal::Center,
            Some(Align::Right) => Horizontal::Right,
            _ if right_to_left(&words(cell)) => Horizontal::Right,
            _ => Horizontal::Left,
        };
        let text = Words::new(spans, ctx.select.and_then(Selecting::take));
        let width = widths.get(column).copied().unwrap_or(CELL_MIN);
        out = out.push(
            container(text)
                .width(Length::Fixed(width))
                .align_x(align)
                .padding([tokens::SP1, tokens::SP3]),
        );
    }
    let surface = ctx.look.p.surface;
    container(out)
        .style(move |_| container::Style {
            background: head.then(|| surface.into()),
            ..container::Style::default()
        })
        .into()
}
