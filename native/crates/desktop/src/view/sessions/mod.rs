//! What the Sessions layouts draw around the terminals: the tab strip, the board, the Side panel
//! and the View menu's popups.

pub(super) mod board;
mod card;
mod changes;
mod checks;
mod http;
pub(super) mod markup;
mod menu;
pub(super) mod mockup;
pub(super) mod panel;
pub(super) mod strip;
pub(super) mod tried;
pub(super) mod tried_full;
pub(super) mod tried_gallery;

pub(super) use menu::{overlays, view_items, WIDTH};

use crate::app::sessions::SessionsMsg;
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Look};
use iced::widget::{container, stack};
use iced::{Element, Length, Padding};

fn send(message: SessionsMsg) -> Msg {
    Msg::Sessions(message)
}

/// Adds what lies over a pane's terminal: the dim on an unworked session and a hyperlink's address.
pub(super) fn over_terminal<'a>(
    app: &'a App,
    i: usize,
    p: Palette,
    body: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let mut layers = stack![body];
    let dim = app.settings.sessions.dim_others
        && app.layout == crate::app::Layout::Grid
        && i != app.focused;
    if let Some(shade) = dim.then(|| ui::sessions::dim_over(&look)).flatten() {
        layers = layers.push(shade);
    }
    if let Some(tip) = address(app, i, &look) {
        layers = layers.push(tip);
    }
    layers.into()
}

/// The real address of a hovered hyperlink whose words differ from it, under the pointer's row.
fn address<'a>(app: &App, i: usize, look: &Look) -> Option<Element<'a, Msg>> {
    let pane = app.panes.get(i)?;
    let (row, found) = super::terminal::hovered_web(app, pane, i)?;
    if !found.hidden_address {
        return None;
    }
    let (_, cell_h) = app.pane_cell(pane);
    let shown = ui::fit_text(&found.url, 72);
    let row = row.saturating_sub(crate::app::rows_window(app, i).0);
    let below = (row + 1) as f32 * cell_h + crate::theme::PANE_PAD;
    Some(
        container(ui::sessions::address_tip(look, shown))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: below,
                left: crate::theme::PANE_PAD,
                right: crate::theme::PANE_PAD,
                bottom: 0.0,
            })
            .into(),
    )
}
