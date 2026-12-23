//! A table in a chat message: columns as wide as their words, in a box that scrolls sideways when it is too wide.

use super::chat_text::{gather, Ctx, PLAIN};
use super::look::Look;
use super::{fonts, tokens, typo::Role};
use dawsha_chat::markdown::{Align, Inline, Table};
use iced::alignment::Horizontal;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::text::Wrapping;
use iced::widget::{container, rich_text, scrollable, Column, Row};
use iced::{Element, Length};

const CELL_MIN: f32 = 80.0;
const CELL_MAX: f32 = 360.0;

pub(super) fn table<M: Clone + 'static>(ctx: &Ctx<'_, M>, table: &Table) -> Element<'static, M> {
    let widths = widths(table);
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
                .fold(CELL_MIN - tokens::SP3 * 2.0, f32::max)
                .min(CELL_MAX);
            widest.max(head).ceil() + tokens::SP3 * 2.0 + 2.0
        })
        .collect()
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
        fonts::ui_medium()
    } else {
        fonts::ui()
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
        let text = rich_text(spans)
            .on_link_click(|message: M| message)
            .wrapping(Wrapping::WordOrGlyph);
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
