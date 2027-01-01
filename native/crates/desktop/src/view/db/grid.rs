//! The result grid: row numbers, sortable headers, only the visible rows, and the cell editor.

use super::db;
use crate::app::db::{follow_ids, Context, DbMsg, Doc, GridMsg, CELL_ID};
use crate::app::Msg;
use crate::ui::grid::{
    self, CellState, CellText, Corner, HeadCell, GRID_ACTIONS, GRID_GUTTER, GRID_HEAD, GRID_ROW,
};
use crate::ui::overlay::{floating, Place};
use crate::ui::sql::{cell_editor, CellKeys};
use crate::ui::{self, icons, IconSize, Ink, Look, Role};
use dawsha_db::grid::{cell_text, visible_range};
use iced::widget::{column, container, mouse_area, responsive, row, Column, Row, Space};
use iced::{Element, Length};

/// Room left after the last row and column for the scrollbars.
const BAR_ROOM: f32 = 10.0;

fn act(message: GridMsg) -> Msg {
    db(DbMsg::Grid(message))
}

/// The grid of a document that has rows, filling the height it is given.
pub(super) fn view<'a>(look: &Look, doc: &'a Doc) -> Element<'a, Msg> {
    let look = *look;
    grid::frame(&look, responsive(move |size| sized(look, doc, size)))
}

fn sized(look: Look, doc: &Doc, size: iced::Size) -> Element<'_, Msg> {
    let height = size.height;
    // What is left beside the last column, so a row's colour reaches its buttons.
    let pinned = if doc.edits.is_some() {
        GRID_ACTIONS
    } else {
        0.0
    };
    let columns: f32 = doc.grid.widths.iter().sum();
    let free = (size.width - GRID_GUTTER - pinned - BAR_ROOM - columns).max(0.0);
    let last = doc.grid.widths.last().copied().unwrap_or(0.0);
    let more = (doc.grid.last_wants - last).clamp(0.0, free);
    doc.grid.stretched.set(more);
    let rest = free - more;
    let total = doc.grid.order.len();
    let (first, last) = visible_range(doc.grid.scroll.1, height - GRID_HEAD, total);
    let shown = &doc.grid.order[first..last];
    let above = pixels(first);
    let below = pixels(total - last) + BAR_ROOM;
    let [head_id, gutter_id, actions_id, bar_id] = follow_ids(doc.id);
    let spacer = |height: f32| Space::new().height(Length::Fixed(height));
    let numbers = shown
        .iter()
        .enumerate()
        .fold(column![spacer(above)], |list, (offset, row)| {
            list.push(number(&look, doc, *row, first + offset + 1))
        })
        .push(spacer(below));
    let gutter = column![
        grid::head_gap(&look, GRID_GUTTER, Corner::TopLeft),
        grid::follower(numbers, gutter_id, false).height(Length::Fill)
    ]
    .width(Length::Fixed(GRID_GUTTER));
    let cells = shown
        .iter()
        .fold(column![spacer(above)], |list: Column<'_, Msg>, row| {
            list.push(line(&look, doc, *row, (rest, more)))
        })
        .push(spacer(below));
    let mut body = column![
        grid::head_band(
            &look,
            grid::follower(header(&look, doc, more), head_id, true).width(Length::Fill)
        ),
        grid::body_scroll(
            &look,
            cells,
            iced::widget::Id::from(format!("db-body-{}", doc.id)),
            |x, y| act(GridMsg::Scrolled(x, y)),
        )
    ]
    .width(Length::Fill);
    if total == 0 {
        body = body
            .push(container(ui::empty_line(&look, "No rows to show.")).padding(ui::tokens::SP3));
    }
    let mut whole = row![gutter, body].height(Length::Fill);
    if doc.edits.is_some() {
        let actions = shown
            .iter()
            .fold(column![spacer(above)], |list, row| {
                list.push(action(&look, doc, *row))
            })
            .push(spacer(below));
        whole = whole.push(
            column![
                grid::head_gap(&look, GRID_ACTIONS, Corner::Square),
                grid::follower(actions, actions_id, false).height(Length::Fill)
            ]
            .width(Length::Fixed(GRID_ACTIONS)),
        );
    }
    // The rows' scrollbar is at the grid's right edge, past the pinned column.
    let x = doc.grid.scroll.0;
    let rows = pixels(total) + BAR_ROOM;
    whole = whole.push(
        column![
            grid::head_gap(&look, BAR_ROOM, Corner::TopRight),
            grid::edge_scroll(&look, rows, bar_id, move |y| act(GridMsg::Scrolled(x, y))),
        ]
        .width(Length::Fixed(BAR_ROOM)),
    );
    let mut pointer = mouse_area(whole);
    if doc.grid.resizing.is_some() {
        pointer = pointer
            .on_move(|point| act(GridMsg::PointerMoved(point.x)))
            .on_release(act(GridMsg::PointerReleased))
            .on_exit(act(GridMsg::PointerReleased));
    }
    let (tip, place) = tip(&look, doc);
    floating(pointer, tip, place)
}

fn pixels(rows: usize) -> f32 {
    f32::from(u16::try_from(rows).unwrap_or(u16::MAX)) * GRID_ROW
}

/// The width column `index` is drawn at, when the last one gets `more`.
fn drawn(doc: &Doc, index: usize, width: f32, more: f32) -> f32 {
    if index + 1 == doc.grid.widths.len() {
        width + more
    } else {
        width
    }
}

fn header<'a>(look: &Look, doc: &'a Doc, more: f32) -> Element<'a, Msg> {
    let Some(result) = doc.result.as_ref() else {
        return Space::new().into();
    };
    let cells = result
        .columns
        .iter()
        .zip(&doc.grid.widths)
        .enumerate()
        .fold(Row::new(), |line, (index, (name, width))| {
            let known = doc.column_meta(index);
            let head = HeadCell {
                name: name.clone(),
                // A Redis key's kind is on its chip already, and the same for every column.
                kind: known
                    .filter(|_| doc.redis.is_none())
                    .map_or_else(String::new, |(c, _)| c.type_name.clone()),
                key: known.is_some_and(|(_, key)| key),
                sort: doc.grid.sort.filter(|s| s.0 == index).map(|s| s.1),
                width: drawn(doc, index, *width, more),
            };
            line.push(grid::head_cell(
                look,
                head,
                act(GridMsg::Sort(index)),
                act(GridMsg::ResizeStart(index)),
            ))
        });
    cells
        .push(grid::head_gap(look, BAR_ROOM, Corner::Square))
        .into()
}

fn state(doc: &Doc, row: usize, column: Option<usize>) -> CellState {
    let edits = doc.edits.as_ref();
    CellState {
        changed: column.is_some_and(|c| edits.is_some_and(|e| e.is_changed(row, c))),
        fresh: edits.is_some_and(|e| e.is_new(row)),
        gone: edits.is_some_and(|e| e.is_gone(row)),
        bad: edits.is_some_and(|e| e.is_failed(row)),
        picked: column.is_some_and(|c| doc.grid.picked == Some((row, c))),
        hover: doc.grid.hover == Some(row),
        selected: doc.grid.selected.contains(&row),
    }
}

fn number<'a>(look: &Look, doc: &Doc, row: usize, shown: usize) -> Element<'a, Msg> {
    let state = state(doc, row, None);
    let label = if state.fresh {
        "new".to_owned()
    } else {
        shown.to_string()
    };
    let chosen = doc.grid.selected.contains(&row);
    let ink = match (state.bad, chosen) {
        (true, _) => Ink::Danger,
        (_, true) => Ink::Accent,
        _ => Ink::Text2,
    };
    let cell = grid::side_cell(
        look,
        ui::tc(look, Role::Secondary, ink, label),
        state,
        GRID_GUTTER,
    );
    if !doc.selecting {
        return cell;
    }
    // In the pane beside the terminals a row's number selects it, for "Put in terminal".
    iced::widget::mouse_area(cell)
        .on_press(act(GridMsg::SelectRow(row)))
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
}

fn action<'a>(look: &Look, doc: &Doc, row: usize) -> Element<'a, Msg> {
    let state = state(doc, row, None);
    let content: Element<'a, Msg> = if state.gone {
        ui::btn(look, ui::Kind::Ghost, "Undo")
            .size(ui::Size::Sm)
            .on_press(act(GridMsg::Undo(row)))
            .into()
    } else if state.hover || doc.grid.picked.is_some_and(|(at, _)| at == row) {
        let mut buttons = Row::new().spacing(0);
        if let Some(edits) = doc.edits.as_ref() {
            let first = doc.result.as_ref().and_then(|result| {
                (0..result.columns.len())
                    .find(|column| edits.blocked(doc.rows(), row, *column).is_none())
            });
            if let Some(column) = first {
                buttons = buttons.push(ui::icon_btn(
                    look,
                    icons::PENCIL,
                    "Edit row",
                    IconSize::Sm,
                    false,
                    Some(act(GridMsg::Edit(row, column))),
                ));
            }
            if edits.deletes_rows() {
                buttons = buttons.push(ui::icon_btn(
                    look,
                    icons::TRASH,
                    "Delete row",
                    IconSize::Sm,
                    false,
                    Some(act(GridMsg::AskDelete(row))),
                ));
            }
        }
        buttons.into()
    } else {
        Space::new().into()
    };
    mouse_area(grid::side_cell(look, content, state, GRID_ACTIONS))
        .on_enter(act(GridMsg::Hover(row)))
        .on_exit(act(GridMsg::Unhover(row)))
        .into()
}

fn line<'a>(look: &Look, doc: &'a Doc, row: usize, (rest, more): (f32, f32)) -> Element<'a, Msg> {
    let editable = doc.edits.is_some()
        || (doc.read_only && doc.info.as_ref().is_some_and(|info| !info.key.is_empty()));
    let editing = doc.grid.editing.as_ref().filter(|c| c.row == row);
    let cells = doc
        .grid
        .widths
        .iter()
        .enumerate()
        .fold(Row::new(), |cells, (column, width)| {
            let width = drawn(doc, column, *width, more);
            if let Some(cell) = editing.filter(|c| c.column == column) {
                return cells.push(cell_editor(
                    look,
                    &cell.content,
                    iced::widget::Id::new(CELL_ID),
                    width,
                    cell.error.is_some(),
                    |action| act(GridMsg::CellText(action)),
                    CellKeys {
                        commit: act(GridMsg::Commit),
                        cancel: act(GridMsg::Cancel),
                        next: act(GridMsg::Tab(false)),
                        previous: act(GridMsg::Tab(true)),
                        save: act(GridMsg::Save),
                        null: act(GridMsg::SetNull),
                    },
                ));
            }
            let value = doc.value(row, column);
            let placeholder = doc.edits.as_ref().and_then(|e| e.placeholder(row, column));
            let (text, kind) = match placeholder {
                Some(text) => (text.to_owned(), CellText::Placeholder),
                None if value.is_null() => ("NULL".to_owned(), CellText::Null),
                None if value.is_number() => (cell_text(&value), CellText::Number),
                None => (cell_text(&value), CellText::Value),
            };
            let open = if editable {
                GridMsg::Edit(row, column)
            } else {
                GridMsg::Inspect(row, column)
            };
            cells.push(grid::cell(
                look,
                text,
                kind,
                state(doc, row, Some(column)),
                width,
                grid::CellPresses {
                    pick: act(GridMsg::Pick(row, column)),
                    open: act(open),
                    menu: db(DbMsg::Context(Context::Cell(row, column))),
                },
            ))
        });
    let cells = cells.push(grid::side_cell(
        look,
        Space::new(),
        state(doc, row, None),
        rest,
    ));
    mouse_area(cells.height(Length::Fixed(GRID_ROW)))
        .on_enter(act(GridMsg::Hover(row)))
        .on_exit(act(GridMsg::Unhover(row)))
        .into()
}

/// The words under the edited cell, and where they go.
fn tip<'a>(look: &Look, doc: &'a Doc) -> (Element<'a, Msg>, Place) {
    let nowhere = Place::Left {
        top: 0.0,
        left: 0.0,
    };
    let (Some(cell), Some(edits)) = (doc.grid.editing.as_ref(), doc.edits.as_ref()) else {
        return (Space::new().into(), nowhere);
    };
    let Some(at) = doc.grid.order.iter().position(|row| *row == cell.row) else {
        return (Space::new().into(), nowhere);
    };
    let nullable = edits.column(cell.column).is_some_and(|c| c.nullable);
    let keys = if nullable {
        "Enter keeps it, Esc cancels, Ctrl+0 sets NULL"
    } else {
        "Enter keeps it, Esc cancels"
    };
    let first: Element<'a, Msg> = match &cell.error {
        Some(error) => ui::tc(look, Role::Label, Ink::Danger, error.clone()).into(),
        None => ui::t(look, Role::Label, crate::shortcuts::shown(keys)).into(),
    };
    let words =
        container(column![first, ui::t(look, Role::Caption, edits.hint(cell.column))].spacing(2))
            .padding([6.0, 8.0]);
    let before: f32 = doc.grid.widths.iter().take(cell.column).sum();
    let place = Place::Left {
        top: GRID_HEAD + pixels(at + 1) - doc.grid.scroll.1,
        left: GRID_GUTTER + before - doc.grid.scroll.0,
    };
    (ui::menu(look, 300.0, vec![words.into()]), place)
}

/// The columns of a table as a list.
pub(super) fn columns<'a>(look: &Look, doc: &'a Doc) -> Element<'a, Msg> {
    let Some(info) = doc.info.as_ref() else {
        return container(ui::empty_line(look, "The columns are not available."))
            .height(Length::Fill)
            .into();
    };
    // Shares of the width, so no column is pushed out of a narrow window.
    let shares = [26, 20, 7, 9];
    let cells = |values: [String; 4]| {
        values
            .into_iter()
            .zip(shares)
            .fold(Row::new(), |line, (value, share)| {
                line.push(
                    container(ui::t(look, Role::Secondary, value))
                        .width(Length::FillPortion(share))
                        .height(Length::Fixed(GRID_ROW))
                        .padding([0.0, 10.0])
                        .align_y(iced::Alignment::Center)
                        .clip(true),
                )
            })
    };
    let rows = info.columns.iter().fold(Column::new(), |rows, column| {
        let null = if column.nullable { "yes" } else { "no" };
        let key = if info.key.contains(&column.name) {
            "primary"
        } else {
            ""
        };
        rows.push(cells([
            column.name.clone(),
            column.type_name.clone(),
            null.to_owned(),
            key.to_owned(),
        ]))
    });
    let head = cells(["Column", "Type", "Null", "Key"].map(str::to_owned));
    let count = format!("{} columns", info.columns.len());
    column![
        grid::frame(look, column![head, ui::seam(look), ui::scroll(look, rows)]),
        ui::t(look, Role::Caption, count)
    ]
    .spacing(ui::tokens::SP2)
    .height(Length::Fill)
    .into()
}
