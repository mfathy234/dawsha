//! Draws the right-click menu at the pointer, or by the row it belongs to for the keyboard.

use super::{db, BAR, TABS};
use crate::app::db::{Context, ContextEntry, ContextMenu, DbMsg, DocKind};
use crate::app::{App, Msg};
use crate::ui::grid::{GRID_GUTTER, GRID_HEAD, GRID_ROW};
use crate::ui::overlay::{drop_down, Place};
use crate::ui::{self, Lead, Look};
use iced::{Element, Size};

const WIDTH: f32 = 260.0;
const ITEM: f32 = ui::tokens::H_LG + ui::tokens::SP_H;
const RULE: f32 = 11.0;

/// Where the documents are drawn in the area the menu is kept inside: the left edge of the grid's frame and the top
/// of what is under a document's bar.
#[derive(Debug, Clone, Copy)]
pub(super) struct Origin {
    pub left: f32,
    pub top: f32,
}

impl Origin {
    /// On the Databases page, beside the `side` wide table list and under the tabs.
    pub(super) fn page(side: f32) -> Self {
        Self {
            left: side,
            top: TABS + BAR,
        }
    }
}

/// Where the menu of a keyboard press opens: under the picked cell, or beside the table list.
fn beside(app: &App, menu: &ContextMenu, origin: Origin) -> (f32, f32) {
    let Context::Cell(row, column) = menu.on else {
        return ((origin.left - ui::tokens::SP5).max(0.0), origin.top);
    };
    let Some(doc) = app.db.active_doc() else {
        return (origin.left, origin.top);
    };
    let at = doc.grid.order.iter().position(|r| *r == row).unwrap_or(0);
    let before: f32 = doc.grid.widths.iter().take(column).sum();
    let editor = match doc.kind {
        DocKind::Query { .. } => app.db.query_editor_height + ui::tokens::SP5,
        DocKind::Table { .. } => 0.0,
    };
    let rows = f32::from(u16::try_from(at + 1).unwrap_or(u16::MAX)) * GRID_ROW;
    (
        origin.left + ui::tokens::SP3 + GRID_GUTTER + before - doc.grid.scroll.0,
        origin.top + editor + GRID_HEAD + rows - doc.grid.scroll.1,
    )
}

/// `base` with the open context menu over it, kept inside `area`.
pub(super) fn layer<'a>(
    look: &Look,
    app: &'a App,
    base: Element<'a, Msg>,
    origin: Origin,
    area: Size,
) -> Element<'a, Msg> {
    let Some(menu) = &app.db.context else {
        // Always the same shape, so scroll positions under it survive the menu opening.
        return iced::widget::stack![base].into();
    };
    let mut choice = 0;
    let mut height = ui::tokens::SP2;
    let items = crate::app::db::context_entries(app, &menu.on)
        .into_iter()
        .map(|entry| match entry {
            ContextEntry::Rule => {
                height += RULE;
                ui::menu_separator(look)
            }
            ContextEntry::Item { label, hint, send } => {
                height += ITEM;
                let current = choice == menu.current && menu.keyboard;
                choice += 1;
                let message = Some(db(DbMsg::ContextRun(Box::new(send))));
                ui::menu_row(look, Lead::None, label, hint, current, message)
            }
        })
        .collect();
    let (left, top) = if menu.keyboard {
        beside(app, menu, origin)
    } else {
        app.db.pointer
    };
    let place = Place::Left {
        top: top.min(area.height - height).max(0.0),
        left: left.min(area.width - WIDTH).max(0.0),
    };
    drop_down(
        base,
        ui::menu(look, WIDTH, items),
        place,
        db(DbMsg::ContextClose),
    )
}
