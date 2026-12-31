//! The Databases screen: the connection's tables on the left, document tabs and the shown table
//! or query on the right. Built only from the design system (`crate::ui`).

pub(crate) mod agent_strip;
pub(super) mod beside;
mod beside_doc;
mod beside_menus;
mod connection_form;
mod context;
mod dialogs;
mod document;
mod explorer;
mod grid;
mod menus;
mod pick;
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
        at_top(ui::empty(
            &look,
            "No database connections yet",
            "Add a SQL Server, PostgreSQL, MySQL, SQLite, MongoDB or Redis connection to browse its tables and run queries.",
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
        responsive(move |size| workspace(app, look, size)).into()
    };
    dialogs::layer(&look, app, body)
}

fn centered<'a>(content: Element<'a, Msg>) -> Element<'a, Msg> {
    container(content).center(Length::Fill).into()
}

/// The first-run words sit at the top of the page, as in Dawsha 1.
fn at_top<'a>(content: Element<'a, Msg>) -> Element<'a, Msg> {
    container(content)
        .padding([ui::tokens::SP5, 0.0])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn workspace(app: &App, look: Look, area: iced::Size) -> Element<'_, Msg> {
    let side = side_width(area.width);
    // Where the pane beside the terminals is, that one draws the question.
    let question = agent_strip::strip(&look, app);
    let main = if app.db.docs.is_empty() {
        column![].push(question).push(document::shown(&look, app))
    } else {
        column![document::tabs(&look, app), ui::seam(&look)]
            .push(question)
            .push(document::shown(&look, app))
    }
    .width(Length::Fill)
    .height(Length::Fill);
    let body = row![explorer::column(&look, app, side), ui::seam_v(&look), main]
        .width(Length::Fill)
        .height(Length::Fill);
    let layered = context::layer(
        &look,
        app,
        menus::layer(&look, app, body.into(), menus::page_place(app, side)),
        context::Origin::page(side),
        area,
    );
    ui::context_area(layered, |point, _| db(DbMsg::ContextAt(point.x, point.y))).into()
}
