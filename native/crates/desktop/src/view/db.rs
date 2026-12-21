//! The native Databases screen: connections and the explorer on the left, the query and its
//! results on the right. Built only from the design system (`crate::ui`).

use crate::app::db::{DbMsg, DbOp};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Kind, Lead, Look, Role, Size, Tone, Verb};
use iced::widget::{column, container, row};
use iced::{Element, Length};

fn db(message: DbMsg) -> Msg {
    Msg::Databases(message)
}

fn run(op: DbOp) -> Msg {
    db(DbMsg::Run(op))
}

/// Draws the database workspace.
pub(super) fn databases_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.db;
    let header = ui::page_header(
        &look,
        "Databases",
        (!state.status.is_empty()).then(|| state.status.clone()),
        vec![ui::btn(&look, Kind::Ghost, "Refresh explorer")
            .icon(icons::REFRESH)
            .on_press(run(DbOp::Explore))
            .into()],
    );
    let body: Element<'_, Msg> = if state.connections.is_empty() && !state.busy {
        ui::page(
            &look,
            column![
                ui::empty(&look, "No database connections yet", "Add a SQLite, PostgreSQL, MySQL, SQL Server or MongoDB connection to browse data and run queries.", vec![]),
                connection_form(&look, app),
            ]
            .spacing(ui::tokens::SP6),
        )
    } else {
        row![
            side(&look, app),
            ui::page(
                &look,
                column![connection_form(&look, app), query(&look, app)].spacing(ui::tokens::SP6)
            )
        ]
        .into()
    };
    let screen: Element<'_, Msg> = column![header, body].into();
    match state.remove_pending.as_ref() {
        Some((_, name)) => {
            let dialog = ui::confirm(
                &look,
                Verb::Remove,
                "connection",
                name,
                "and its saved password or connection string are removed from this computer. The database itself is not changed.",
                db(DbMsg::ConfirmRemove(true)),
                db(DbMsg::ConfirmRemove(false)),
            );
            ui::modal(&look, screen, dialog, db(DbMsg::ConfirmRemove(false)))
        }
        None => screen,
    }
}

fn side<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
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
                    Some(db(DbMsg::AskRemove(id.clone()))),
                ))
                .on_press(db(DbMsg::Select(id))),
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
                ui::chip(look, Tone::Neutral, schema.clone())
                    .on_press(db(DbMsg::Schema(schema.clone()))),
            );
        }
        explorer = explorer.push(container(schemas.wrap()).padding([0.0, ui::tokens::SP2]));
    }
    let mut tables = column![].spacing(2);
    for name in &state.tables {
        tables = tables.push(
            ui::list_row(look, name.clone())
                .light()
                .lead(Lead::Icon(icons::TAB_LIST))
                .on_press(db(DbMsg::Table(name.clone()))),
        );
    }
    for value in &state.columns {
        tables = tables.push(
            container(ui::t(look, Role::MonoSm, value.clone())).padding([2.0, ui::tokens::SP6]),
        );
    }
    explorer = explorer.push(tables);
    let foot = row![
        ui::btn(look, Kind::Ghost, "Saved queries")
            .size(Size::Sm)
            .on_press(run(DbOp::LoadSaved)),
        ui::btn(look, Kind::Ghost, "History")
            .size(Size::Sm)
            .on_press(run(DbOp::LoadHistory))
    ]
    .spacing(ui::tokens::SP1);
    ui::sidebar(
        look,
        ui::t(look, Role::SectionTitle, "Data").into(),
        column![list, explorer].spacing(ui::tokens::SP4).into(),
        foot.into(),
    )
}

fn connection_form<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let s = &app.db;
    let field = |label: &'static str, value: &'a str, key: &'static str| -> Element<'a, Msg> {
        ui::field(look, "", value)
            .label(label)
            .on_input(move |v| db(DbMsg::Field(key, v)))
            .into()
    };
    let form = column![
        row![
            field("Name", &s.name, "name"),
            field("Engine", &s.engine, "engine")
        ]
        .spacing(ui::tokens::SP3),
        row![
            field("Host", &s.host, "host"),
            field("Port", &s.port, "port"),
            field("Database", &s.database, "database")
        ]
        .spacing(ui::tokens::SP3),
        row![
            ui::field(look, "", s.file.as_str())
                .label("SQLite file")
                .mono()
                .on_input(|v| db(DbMsg::Field("file", v))),
            field("Username", &s.user, "user"),
            ui::field(look, "", s.password.as_str())
                .label("Password")
                .secure()
                .on_input(|v| db(DbMsg::Field("password", v))),
        ]
        .spacing(ui::tokens::SP3),
        ui::field(look, "", s.connection_string.as_str())
            .label("Connection string")
            .help("Optional. Used instead of the fields above.")
            .mono()
            .on_input(|v| db(DbMsg::Field("connection_string", v))),
        row![
            ui::check(look, "Use SSL", s.ssl, |v| db(DbMsg::Toggle("ssl", v))),
            ui::check(look, "Read only", s.read_only, |v| db(DbMsg::Toggle(
                "read_only",
                v
            ))),
            ui::check(
                look,
                "Windows authentication (SQL Server)",
                s.auth_windows,
                |v| db(DbMsg::Toggle("auth_windows", v))
            ),
        ]
        .spacing(ui::tokens::SP5),
        row![
            iced::widget::Space::new().width(Length::Fill),
            ui::btn(look, Kind::Default, "Test connection").on_press(run(DbOp::Test)),
            ui::btn(look, Kind::Primary, "Save connection").on_press(run(DbOp::Save)),
        ]
        .spacing(ui::tokens::SP2),
    ]
    .spacing(ui::tokens::SP3);
    ui::card_headed(look, "Connection", vec![], form).into()
}

fn query<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let s = &app.db;
    let tools = vec![
        ui::btn(look, Kind::Ghost, "Explain")
            .size(Size::Sm)
            .on_press(run(DbOp::Explain))
            .into(),
        ui::btn(look, Kind::Ghost, "Cancel")
            .size(Size::Sm)
            .on_press(run(DbOp::Cancel))
            .into(),
        ui::btn(look, Kind::Primary, "Run")
            .icon(icons::PLAY)
            .size(Size::Sm)
            .on_press(run(DbOp::Query))
            .into(),
    ];
    let editor = ui::code_editor(look, &s.editor, |action| db(DbMsg::Edit(action)), 150.0);
    let mut picks = row![].spacing(ui::tokens::SP1);
    for (name, sql) in &s.saved {
        picks = picks.push(
            ui::chip(look, Tone::Neutral, name.clone()).on_press(db(DbMsg::SetQuery(sql.clone()))),
        );
    }
    for sql in s.history.iter().take(8) {
        picks = picks.push(
            ui::chip(look, Tone::Muted, sql.chars().take(40).collect::<String>())
                .mono()
                .on_press(db(DbMsg::SetQuery(sql.clone()))),
        );
    }
    let save = row![
        ui::field(look, "Name this query", s.query_name.as_str())
            .compact()
            .on_input(|v| db(DbMsg::Field("query_name", v)))
            .width(Length::Fixed(260.0)),
        ui::btn(look, Kind::Default, "Save query")
            .size(Size::Sm)
            .on_press(run(DbOp::SaveQuery)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let mut col = column![editor, picks.wrap(), save, results(look, app)].spacing(ui::tokens::SP3);
    if let Some(_row) = s.edit_row {
        col = col.push(ui::card(
            look,
            column![
                ui::field(
                    look,
                    "null or 12 are read as JSON values",
                    s.edit_value.as_str()
                )
                .label(format!("New value for {}", s.edit_column))
                .mono()
                .on_input(|v| db(DbMsg::CellValue(v))),
                row![
                    iced::widget::Space::new().width(Length::Fill),
                    ui::btn(look, Kind::Default, "Discard").on_press(db(DbMsg::DiscardCell)),
                    ui::btn(look, Kind::Primary, "Save cell").on_press(run(DbOp::SaveCell)),
                ]
                .spacing(ui::tokens::SP2),
            ]
            .spacing(ui::tokens::SP3),
        ));
    }
    ui::card_headed(look, "Query", tools, col).into()
}

fn results<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let Some(result) = app.db.result.as_ref() else {
        return ui::empty_line(look, "Run a query to see its rows here.");
    };
    let width = Length::Fixed(160.0);
    let mut header = row![];
    for name in &result.columns {
        header = header.push(ui::head_cell(look, name.clone(), width));
    }
    let start = app.db.page.saturating_mul(100);
    let can_edit = app.db.edit_info.is_some();
    let mut rows = column![header];
    for (row_index, values) in result.rows.iter().enumerate().skip(start).take(100) {
        let mut line = row![];
        for (column_index, value) in values.iter().enumerate() {
            let column = result
                .columns
                .get(column_index)
                .cloned()
                .unwrap_or_default();
            let null = value.is_null();
            let shown = if null {
                "null".to_string()
            } else {
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_string)
            };
            line = line.push(ui::data_cell(
                look,
                shown,
                null,
                width,
                can_edit.then(|| db(DbMsg::EditCell(row_index, column))),
            ));
        }
        rows = rows.push(column![line, ui::seam(look)]);
    }
    let pages = result.rows.len().div_ceil(100).max(1);
    let pager = row![
        ui::t(
            look,
            Role::Secondary,
            format!(
                "Page {} of {pages} · {} rows",
                app.db.page + 1,
                result.row_count
            )
        ),
        iced::widget::Space::new().width(Length::Fill),
        ui::icon_btn(
            look,
            icons::PREV,
            "Previous page",
            IconSize::Md,
            false,
            Some(db(DbMsg::Page(false)))
        ),
        ui::icon_btn(
            look,
            icons::NEXT,
            "Next page",
            IconSize::Md,
            false,
            Some(db(DbMsg::Page(true)))
        ),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center);
    let mut col = column![
        pager,
        ui::table_frame(
            look,
            iced::widget::scrollable(rows)
                .direction(iced::widget::scrollable::Direction::Both {
                    vertical: Default::default(),
                    horizontal: Default::default()
                })
                .height(Length::Fixed(360.0))
        )
    ]
    .spacing(ui::tokens::SP2);
    if let Some(reason) = app
        .db
        .edit_info
        .as_ref()
        .and_then(|info| info.reason.as_ref())
    {
        col = col.push(ui::t(look, Role::Secondary, reason.clone()));
    }
    col.into()
}
