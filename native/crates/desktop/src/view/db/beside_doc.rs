//! What the pane beside the terminals shows under its header: the bar with the table picker, the shown table or
//! query, and the foot that hands rows to a session.

use super::{beside_menus, db, grid, query as query_view, table as table_view, BAR};
use crate::app::db::{BesideMsg, DbMenu, DbMsg, Doc, DocKind, GridMsg, Mode};
use crate::app::{App, Msg};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

/// The height the foot and the status line under it take.
pub(super) const FOOT: f32 = 68.0;
/// Below this width Query and Export show as icons, so the bar stays one line.
const NARROW: f32 = 620.0;

fn act(message: GridMsg) -> Msg {
    db(DbMsg::Grid(message))
}

fn beside(message: BesideMsg) -> Msg {
    db(DbMsg::Beside(message))
}

/// The bar: the table picker, Data or Columns, reload, Query and Export.
pub(super) fn bar<'a>(
    look: &Look,
    app: &'a App,
    doc: Option<&'a Doc>,
    width: f32,
) -> Element<'a, Msg> {
    let narrow = width < NARROW;
    let redis = app.db.engine() == "redis";
    let (icon, label) = match doc {
        Some(doc) => match &doc.kind {
            DocKind::Table { table, .. } if redis => (icons::KEY, table.clone()),
            DocKind::Table { table, .. } => (icons::TABLE, table.clone()),
            DocKind::Query { .. } => (icons::TERMINAL, doc.title(app.db.engine())),
        },
        None if redis => (icons::KEY, "Keys".to_owned()),
        None => (icons::TABLE, "Tables".to_owned()),
    };
    let open = app.db.menu == Some(DbMenu::Tables);
    let picker = container(ui::tree::picker(
        look,
        icon,
        &ui::fit_text(&label, if narrow { 12 } else { 18 }),
        db(DbMsg::Menu((!open).then_some(DbMenu::Tables))),
    ))
    .width(Length::Fixed(if narrow { 150.0 } else { 190.0 }));
    let mut line = row![picker]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if let Some(info) = doc.and_then(|doc| doc.redis.as_ref()) {
        line = line.push(ui::chip(look, ui::Tone::Muted, info.kind.name()).size(ui::ChipSize::Sm));
    }
    let table = doc.filter(|doc| matches!(doc.kind, DocKind::Table { .. }));
    if let Some(doc) = table.filter(|_| !redis) {
        let mode = |label: &str, mode: Mode| {
            ui::segment(label, doc.mode == mode, act(GridMsg::Mode(mode)))
        };
        line = line.push(ui::segmented(
            look,
            ui::SegStyle::Quiet,
            true,
            vec![mode("Data", Mode::Data), mode("Columns", Mode::Columns)],
        ));
    }
    line = line.push(Space::new().width(Length::Fill));
    if let Some(doc) = doc {
        line = line.push(ui::icon_btn(
            look,
            icons::REFRESH,
            "Reload rows",
            IconSize::Md,
            false,
            doc.running.is_none().then(|| beside(BesideMsg::Refresh)),
        ));
    }
    if app.db.engine() != "mongodb" && app.db.connection().is_some() {
        let on = doc.is_some_and(|doc| matches!(doc.kind, DocKind::Query { .. }));
        line = line.push(if narrow {
            ui::icon_toggle(
                look,
                icons::TERMINAL,
                "Query",
                on,
                Some(beside(BesideMsg::Query)),
            )
        } else if on {
            // Shown, not the main action: the quiet chip of a chosen segment. Run is the one filled button.
            ui::segmented(
                look,
                ui::SegStyle::Quiet,
                true,
                vec![ui::segmented::Segment {
                    lead: Some(icons::TERMINAL),
                    ..ui::segment("Query", true, beside(BesideMsg::Query))
                }],
            )
        } else {
            ui::btn(look, Kind::Default, "Query")
                .size(Size::Sm)
                .icon(icons::TERMINAL)
                .on_press(beside(BesideMsg::Query))
                .into()
        });
    }
    if let Some(doc) = table {
        let export = doc
            .result
            .as_ref()
            .map(|_| db(DbMsg::Menu(Some(DbMenu::Export))));
        line = line.push(if narrow {
            ui::icon_btn(
                look,
                icons::DOWNLOAD,
                "Export…",
                IconSize::Md,
                false,
                export,
            )
        } else {
            table_view::export_button(look, doc)
        });
    }
    container(line)
        .height(Length::Fixed(BAR))
        .padding([0.0, ui::tokens::SP3])
        .align_y(iced::Alignment::Center)
        .into()
}

/// The note that an agent worked after the rows were read. Nothing is read again until the person asks.
pub(super) fn stale<'a>(look: &Look, agent: &str) -> Element<'a, Msg> {
    let refresh = ui::btn(look, Kind::Default, "Refresh")
        .size(Size::Sm)
        .on_press(beside(BesideMsg::Refresh));
    container(ui::callout(
        look,
        ui::Severity::Info,
        format!(
            "“{}” worked after these rows were loaded. They may have changed.",
            ui::fit_text(agent, 28)
        ),
        Some(refresh.into()),
    ))
    .padding(iced::Padding {
        top: 0.0,
        right: ui::tokens::SP3,
        bottom: ui::tokens::SP2,
        left: ui::tokens::SP3,
    })
    .into()
}

/// The row filter and Add row, on the line under the bar.
fn second_bar<'a>(look: &Look, app: &App, doc: &'a Doc) -> Element<'a, Msg> {
    let filter = ui::field(look, "Filter rows", doc.grid.filter.as_str())
        .search()
        .compact()
        .on_input(|value| act(GridMsg::Filter(value)));
    let mut line = row![container(filter).width(Length::Fill)]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if doc.edits.as_ref().is_some_and(|edits| edits.adds_rows()) {
        line = line.push(
            ui::btn(look, Kind::Default, "Add row")
                .size(Size::Sm)
                .on_press(act(GridMsg::AddRow)),
        );
    } else if app.db.read_only() && doc.notice.is_none() {
        line = line.push(super::table::read_only_button(look));
    }
    line.into()
}

/// A table: the row filter, the grid or the column list, the pending changes, the foot.
pub(super) fn table<'a>(look: &Look, app: &'a App, doc: &'a Doc) -> Element<'a, Msg> {
    let mut body = column![].spacing(ui::tokens::SP2);
    if doc.mode == Mode::Data {
        body = body.push(second_bar(look, app, doc));
    }
    if let Some(notice) = &doc.notice {
        body = body.push(ui::callout(
            look,
            ui::Severity::Info,
            format!("Editing is off. {notice}"),
            None,
        ));
    }
    body = body.push(match doc.mode {
        Mode::Data => table_view::data(look, doc),
        Mode::Columns => grid::columns(look, doc),
    });
    if doc.mode == Mode::Data {
        body = table_view::changes(look, app, doc, body);
        body = body.push(foot(look, app, doc));
    }
    body = body.push(table_view::status(look, doc));
    container(body)
        .padding([0.0, ui::tokens::SP3])
        .height(Length::Fill)
        .into()
}

/// A query: the page's own editor, bar and result, with the foot under them.
pub(super) fn query<'a>(look: &Look, app: &'a App, doc: &'a Doc) -> Element<'a, Msg> {
    let rows = doc
        .result
        .as_ref()
        .is_some_and(|result| !result.columns.is_empty());
    let mut parts = column![container(query_view::document(look, app, doc)).height(Length::Fill)];
    if rows {
        parts = parts.push(container(foot(look, app, doc)).padding(iced::Padding {
            top: 0.0,
            right: ui::tokens::SP3,
            bottom: ui::tokens::SP2,
            left: ui::tokens::SP3,
        }));
    }
    parts.height(Length::Fill).into()
}

/// "Put in terminal", how many rows it takes, and Clear.
fn foot<'a>(look: &Look, app: &'a App, doc: &'a Doc) -> Element<'a, Msg> {
    let selected = doc.selected_rows().len();
    let (given, total) = crate::app::db::put_rows(doc);
    let sessions = crate::app::db::ask_sessions(app).len();
    let words = if sessions == 0 {
        "Open a Claude or Codex session to send rows".to_owned()
    } else if selected == 1 {
        "1 row selected".to_owned()
    } else if selected > 0 && given.len() < selected {
        format!("{selected} rows selected, the first {} go", given.len())
    } else if selected > 0 {
        format!("{selected} rows selected")
    } else if given.len() < total {
        format!("The first {} of {total} rows", given.len())
    } else if total == 1 {
        "The 1 row shown".to_owned()
    } else {
        format!("All {total} rows shown")
    };
    let put = ui::btn(look, Kind::Default, "Put in terminal")
        .size(Size::Sm)
        .icon(icons::TERMINAL)
        .on_press_maybe((!given.is_empty() && sessions > 0).then(|| beside(BesideMsg::Put)));
    let put: Element<'a, Msg> = if sessions == 0 {
        ui::tip_on(look, put, "Start an agent session to put rows in it")
    } else {
        put.into()
    };
    let mut line = row![
        put,
        container(ui::tc(look, Role::Secondary, Ink::Text2, words))
            .width(Length::Fill)
            .clip(true),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center);
    if selected > 0 {
        line = line.push(
            ui::btn(look, Kind::Ghost, "Clear")
                .size(Size::Sm)
                .on_press(beside_menus::clear_rows()),
        );
    }
    line.into()
}

/// No table is shown yet: the tables and queries to pick from, as in the picker.
pub(super) fn start<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let list = column(beside_menus::tables(look, app)).spacing(1);
    container(ui::scroll(look, list))
        .padding([0.0, ui::tokens::SP3])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
