//! Database view section.

use crate::app::db::{DbMsg, DbOp};
use crate::app::{App, Msg};
use crate::ui::{self, icons, IconSize, Kind, Lead, Look, Role, Tone};
use iced::widget::{column, container, row};
use iced::{Element, Length};

fn db(message: DbMsg) -> Msg {
    Msg::Databases(message)
}
fn run(op: DbOp) -> Msg {
    db(DbMsg::Run(op))
}

pub(super) fn connection_bar<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let state = &app.db;
    let selected_database = if state.selected_database.is_empty() {
        &state.database
    } else {
        &state.selected_database
    };
    let database: Element<'a, Msg> = if state.database_catalogs.len() > 1 {
        ui::btn(look, Kind::Default, selected_database.clone())
            .size(ui::Size::Sm)
            .icon(icons::CHEVRON_DOWN)
            .on_press_maybe((!state.busy).then_some(db(DbMsg::ToggleCatalogs)))
            .into()
    } else {
        ui::t(
            look,
            Role::Secondary,
            if selected_database.is_empty() {
                "No database selected"
            } else {
                selected_database
            },
        )
        .into()
    };
    let mut connections = Vec::new();
    for value in &state.connections {
        let id = value["id"].as_str().unwrap_or("").to_owned();
        let name = value["name"].as_str().unwrap_or("Connection");
        connections.push(ui::segment_maybe(
            name,
            state.selected == id,
            (state.edit_row.is_none() && !state.busy && state.selected != id)
                .then_some(db(DbMsg::SwitchConnection(id))),
        ));
    }
    row![
        ui::segmented(look, ui::SegStyle::Quiet, true, connections),
        iced::widget::Space::new().width(Length::Fill),
        database,
        ui::icon_btn(
            look,
            icons::REFRESH,
            "Refresh explorer",
            IconSize::Md,
            false,
            (!state.busy).then_some(run(DbOp::Explore))
        ),
        ui::icon_btn(
            look,
            icons::TOOL_EDIT,
            "Edit connection",
            IconSize::Md,
            false,
            (state.edit_row.is_none() && !state.busy)
                .then_some(db(DbMsg::Select(state.selected.clone())))
        ),
        ui::icon_btn(
            look,
            icons::PLUS,
            "New connection",
            IconSize::Md,
            false,
            (state.edit_row.is_none() && !state.busy).then_some(db(DbMsg::OpenForm)),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .into()
}

pub(super) fn side<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let state = &app.db;
    let mut list = column![ui::group_header(
        look,
        "Connections",
        vec![ui::counter(
            look,
            Tone::Neutral,
            state.connections.len().to_string()
        )]
    )]
    .spacing(2);
    for value in &state.connections {
        let id = value["id"].as_str().unwrap_or("").to_owned();
        let name = value["name"]
            .as_str()
            .unwrap_or("Unnamed connection")
            .to_owned();
        let engine = value["engine"].as_str().unwrap_or("").to_owned();
        list = list.push(
            ui::list_row(look, name)
                .lead(Lead::Icon(icons::INVENTORY))
                .secondary(engine)
                .selected(id == state.selected)
                .trailing(ui::icon_btn(
                    look,
                    icons::CLOSE,
                    "Remove connection",
                    IconSize::Sm,
                    false,
                    (state.edit_row.is_none() && !state.busy)
                        .then_some(db(DbMsg::AskRemove(id.clone()))),
                ))
                .on_press_maybe(
                    (state.edit_row.is_none() && !state.busy).then_some(db(DbMsg::Select(id))),
                ),
        );
    }
    let mut explorer = column![
        ui::group_header(look, "Explorer", vec![]),
        container(
            ui::field(look, "Filter tables and collections", state.filter.as_str())
                .search()
                .compact()
                .on_input(|value| db(DbMsg::Field("filter", value)))
        )
        .padding([0.0, ui::tokens::SP2]),
    ]
    .spacing(ui::tokens::SP2);
    if !state.schemas.is_empty() {
        let mut schemas = row![].spacing(ui::tokens::SP1);
        for schema in &state.schemas {
            schemas = schemas.push(
                ui::chip(look, Tone::Neutral, schema.clone()).on_press_maybe(
                    (state.edit_row.is_none() && !state.busy)
                        .then_some(db(DbMsg::Schema(schema.clone()))),
                ),
            );
        }
        explorer = explorer.push(container(schemas.wrap()).padding([0.0, ui::tokens::SP2]));
    }
    let mut tables = column![].spacing(2);
    for table in &state.tables {
        let is_view = table.kind.eq_ignore_ascii_case("view");
        tables = tables.push(
            ui::list_row(look, table.name.clone())
                .light()
                .lead(Lead::Icon(if is_view {
                    icons::READING
                } else {
                    icons::TAB_LIST
                }))
                .secondary(if is_view { "View" } else { "" })
                .on_press_maybe(
                    (state.edit_row.is_none() && !state.busy)
                        .then_some(db(DbMsg::Table(table.name.clone()))),
                ),
        );
    }
    for value in &state.columns {
        tables = tables.push(
            container(ui::t(look, Role::MonoSm, value.clone())).padding([2.0, ui::tokens::SP6]),
        );
    }
    if let Some((operation @ (DbOp::Catalogs | DbOp::Explore | DbOp::Columns), error)) =
        state.document_error.as_ref()
    {
        let retry = if *operation == DbOp::Columns {
            DbOp::Columns
        } else if *operation == DbOp::Catalogs {
            DbOp::Catalogs
        } else {
            DbOp::Explore
        };
        explorer = explorer.push(ui::error_block(
            look,
            if *operation == DbOp::Catalogs {
                "The database list could not be loaded"
            } else {
                "The explorer could not be loaded"
            },
            "Check the connection and try again.",
            Some(error.clone()),
            vec![ui::btn(look, Kind::Default, "Retry")
                .on_press(run(retry))
                .into()],
        ));
    } else {
        explorer = explorer.push(tables);
    }
    if !state.saved.is_empty() {
        explorer = explorer.push(ui::group_header(look, "Saved queries", vec![]));
        for saved in &state.saved {
            explorer = explorer.push(
                ui::list_row(look, saved.name.clone())
                    .light()
                    .lead(Lead::Icon(icons::FILE))
                    .on_press_maybe(
                        (state.edit_row.is_none() && !state.busy)
                            .then_some(db(DbMsg::SetQuery(saved.sql.clone()))),
                    ),
            );
        }
    }
    let foot = row![
        ui::icon_btn(
            look,
            icons::SEARCH,
            "Discover local databases",
            IconSize::Sm,
            false,
            (!state.busy).then_some(run(DbOp::Discover)),
        ),
        ui::icon_btn(
            look,
            icons::FILE,
            "Saved queries",
            IconSize::Sm,
            false,
            (!state.busy).then_some(run(DbOp::LoadSaved)),
        ),
        ui::icon_btn(
            look,
            icons::HISTORY,
            "Query history",
            IconSize::Sm,
            false,
            (!state.busy).then_some(run(DbOp::LoadHistory)),
        ),
        ui::icon_btn(
            look,
            icons::ERASER,
            "Clear history",
            IconSize::Sm,
            false,
            (!state.busy).then_some(db(DbMsg::AskClearHistory)),
        ),
    ]
    .spacing(ui::tokens::SP1);
    ui::sidebar(
        look,
        ui::t(look, Role::SectionTitle, "Data").into(),
        column![list, explorer].spacing(ui::tokens::SP4).into(),
        foot.into(),
    )
}
