//! The Databases screen: the connection's tables on the left, document tabs and the shown table
//! or query on the right. Built only from the design system (`crate::ui`).

mod connection_form;
mod dialogs;
mod document;
mod explorer;
mod grid;
mod menus;
mod query;
mod table;

use crate::app::db::DbMsg;
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look};
use iced::widget::{column, container, responsive, row};
use iced::{Element, Length};

/// Height of the tab strip, its accent line included.
const TABS: f32 = 34.0;
/// Height of a document's bar.
const BAR: f32 = 44.0;

fn db(message: DbMsg) -> Msg {
    Msg::Databases(message)
}

fn side_width(total: f32) -> f32 {
    if total <= 1100.0 {
        220.0
    } else {
        260.0
    }
}

/// Draws the database workspace.
pub(super) fn databases_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.db;
    let body: Element<'_, Msg> = if let Some(error) = state.load_error.as_ref() {
        centered(ui::error_block(
            &look,
            "Connections could not be loaded",
            "Nothing was changed. Repair or move the file, then try again.",
            Some(error.clone()),
            vec![ui::btn(&look, Kind::Default, "Retry")
                .on_press(db(DbMsg::Load))
                .into()],
        ))
    } else if !state.loaded && state.connections.is_empty() {
        centered(ui::loading(&look, "Loading…"))
    } else if state.connections.is_empty() {
        centered(ui::empty(
            &look,
            "No database connections yet",
            "Add a SQL Server, PostgreSQL, MySQL, SQLite or MongoDB connection to browse its tables and run queries.",
            vec![
                ui::btn(&look, Kind::Primary, "New connection")
                    .on_press(db(DbMsg::OpenForm))
                    .into(),
                ui::btn(&look, Kind::Default, "Discover local databases")
                    .on_press(db(DbMsg::Discover))
                    .into(),
            ],
        ))
    } else {
        responsive(move |size| workspace(app, look, side_width(size.width))).into()
    };
    dialogs::layer(&look, app, body)
}

fn centered<'a>(content: Element<'a, Msg>) -> Element<'a, Msg> {
    container(content).center(Length::Fill).into()
}

fn workspace(app: &App, look: Look, side: f32) -> Element<'_, Msg> {
    let main = column![
        document::tabs(&look, app),
        ui::seam(&look),
        document::shown(&look, app)
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    let body = row![explorer::column(&look, app, side), ui::seam_v(&look), main]
        .width(Length::Fill)
        .height(Length::Fill);
    menus::layer(&look, app, body.into(), side)
}
