//! Where the database pane stands among the terminals: the pane itself, the gap that resizes it and the switch of a
//! column it shares with the docked panel.

use crate::app::db::{BesideMsg, DbMsg, SWITCH};
use crate::app::{App, Msg};
use crate::theme::{Palette, GAP};
use crate::ui::Look;
use iced::widget::container;
use iced::{Element, Padding, Vector};

fn at<'a>(content: Element<'a, Msg>, left: f32, top: f32) -> Element<'a, Msg> {
    container(content)
        .padding(Padding {
            top,
            left,
            right: 0.0,
            bottom: 0.0,
        })
        .into()
}

/// The pane and what belongs to it, each placed in the area the terminals are placed in.
pub(super) fn layers(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let Some(rect) = app.db_pane_rect() else {
        return Vec::new();
    };
    let mut parts = vec![at(super::db::beside::pane(app, p, rect), rect.x, rect.y)];
    let columns = app.columns();
    if columns.shared {
        let switch = super::db::beside::switch(app, p, rect.w);
        parts.push(at(switch, rect.x, rect.y - SWITCH));
    }
    if columns.fills {
        return parts;
    }
    let send = |message| Msg::Databases(DbMsg::Beside(message));
    let top = if columns.shared {
        rect.y - SWITCH
    } else {
        rect.y
    };
    let height = rect.h + rect.y - top;
    let left = if app.db_pane_left() {
        rect.x + rect.w
    } else {
        rect.x - GAP
    };
    let gap = crate::ui::gutter::gutter(
        &Look::new(p),
        Vector::new(GAP, height),
        true,
        false,
        send(BesideMsg::DragStart),
        move |delta| send(BesideMsg::Drag(delta)),
        send(BesideMsg::DragEnd),
        send(BesideMsg::DragReset),
    );
    parts.push(at(gap, left.max(0.0), top));
    parts
}
