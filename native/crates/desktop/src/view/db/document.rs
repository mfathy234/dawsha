//! Database view section.

use crate::app::db::{DbMsg, DbOp};
use crate::app::{App, Msg};
use crate::ui::{self, icons, IconSize, Kind, Look, Role, Size, Tone};
use iced::widget::{column, row};
use iced::{Element, Length};

fn db(message: DbMsg) -> Msg {
    Msg::Databases(message)
}
fn run(op: DbOp) -> Msg {
    db(DbMsg::Run(op))
}

pub(super) fn query<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let s = &app.db;
    let query_ready = !s.editor.text().trim().is_empty();
    let tools = vec![
        ui::btn(look, Kind::Ghost, "Explain")
            .size(Size::Sm)
            .on_press_maybe((query_ready && !s.busy).then_some(run(DbOp::Explain)))
            .into(),
        if s.query_running {
            ui::btn(look, Kind::Default, "Cancel")
                .size(Size::Sm)
                .on_press(run(DbOp::Cancel))
                .into()
        } else {
            iced::widget::Space::new().width(Length::Fixed(0.0)).into()
        },
        ui::btn(look, Kind::Primary, "Run")
            .icon(icons::PLAY)
            .size(Size::Sm)
            .on_press_maybe((query_ready && !s.busy).then_some(run(DbOp::Query)))
            .into(),
    ];
    let editor = ui::code_editor(
        look,
        &s.editor,
        |action| db(DbMsg::Edit(action)),
        s.query_editor_height,
    );
    let mut picks = row![].spacing(ui::tokens::SP1);
    for query in &s.saved {
        picks = picks.push(
            ui::chip(look, Tone::Neutral, query.name.clone()).on_press_maybe(
                (s.edit_row.is_none() && !s.busy).then_some(db(DbMsg::SetQuery(query.sql.clone()))),
            ),
        );
    }
    for sql in s.history.iter().take(8) {
        picks = picks.push(
            ui::chip(look, Tone::Muted, sql.chars().take(40).collect::<String>())
                .mono()
                .on_press_maybe(
                    (s.edit_row.is_none() && !s.busy).then_some(db(DbMsg::SetQuery(sql.clone()))),
                ),
        );
    }
    let saved_actions = s
        .saved
        .iter()
        .fold(row![].spacing(ui::tokens::SP1), |line, query| {
            line.push(
                ui::list_row(look, query.name.clone()).light().trailing(
                    row![
                        ui::btn(look, Kind::Ghost, "Rename")
                            .size(Size::Sm)
                            .on_press_maybe(
                                (!s.busy).then_some(db(DbMsg::RenameSaved(query.id.clone())))
                            ),
                        ui::icon_btn(
                            look,
                            icons::CLOSE,
                            "Delete saved query",
                            IconSize::Sm,
                            false,
                            (!s.busy).then_some(db(DbMsg::AskSavedRemove(query.id.clone())))
                        ),
                    ]
                    .spacing(ui::tokens::SP1),
                ),
            )
        });
    let save = row![
        ui::field(look, "Name this query", s.query_name.as_str())
            .compact()
            .on_input(|v| db(DbMsg::Field("query_name", v)))
            .width(Length::Fixed(260.0)),
        ui::btn(look, Kind::Default, "Save query")
            .size(Size::Sm)
            .on_press_maybe((query_ready && !s.busy).then_some(run(DbOp::SaveQuery))),
        ui::btn(look, Kind::Ghost, "Export CSV")
            .size(Size::Sm)
            .on_press_maybe(
                s.result
                    .as_ref()
                    .map(|_| db(DbMsg::Export(dawsha_db::export::ExportFormat::Csv)))
            ),
        ui::btn(look, Kind::Ghost, "JSON")
            .size(Size::Sm)
            .on_press_maybe(
                s.result
                    .as_ref()
                    .map(|_| db(DbMsg::Export(dawsha_db::export::ExportFormat::Json)))
            ),
        ui::btn(look, Kind::Ghost, "Markdown")
            .size(Size::Sm)
            .on_press_maybe(
                s.result
                    .as_ref()
                    .map(|_| db(DbMsg::Export(dawsha_db::export::ExportFormat::Markdown)))
            ),
        ui::btn(look, Kind::Ghost, "SQL inserts")
            .size(Size::Sm)
            .on_press_maybe(
                s.result
                    .as_ref()
                    .map(|_| db(DbMsg::Export(dawsha_db::export::ExportFormat::Sql)))
            ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let mut col = column![
        picks.wrap(),
        saved_actions.wrap(),
        save.wrap(),
        editor,
        ui::splitter(look, s.query_editor_height, |height| {
            db(DbMsg::ResizeQueryEditor(height))
        }),
        results(look, app)
    ]
    .spacing(ui::tokens::SP3);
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
                    ui::btn(look, Kind::Default, "Discard")
                        .on_press_maybe((!app.db.busy).then_some(db(DbMsg::DiscardCell))),
                    ui::btn(look, Kind::Primary, "Save cell")
                        .on_press_maybe((!app.db.busy).then_some(run(DbOp::SaveCell))),
                ]
                .spacing(ui::tokens::SP2),
            ]
            .spacing(ui::tokens::SP3),
        ));
    }
    ui::card_headed(look, "Query", tools, col).into()
}

pub(super) fn table_document<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let mut toolbar = row![
        ui::t(look, Role::SectionTitle, app.db.table.clone()),
        iced::widget::Space::new().width(Length::Fill),
        ui::btn(look, Kind::Default, "Query").on_press_maybe(
            (app.db.edit_row.is_none() && !app.db.busy).then_some(db(DbMsg::QueryDocument))
        ),
        ui::icon_btn(
            look,
            icons::REFRESH,
            "Refresh rows",
            IconSize::Md,
            false,
            (app.db.edit_row.is_none() && !app.db.busy).then_some(run(DbOp::Preview)),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    for (label, format) in [
        ("CSV", dawsha_db::export::ExportFormat::Csv),
        ("JSON", dawsha_db::export::ExportFormat::Json),
        ("Markdown", dawsha_db::export::ExportFormat::Markdown),
        ("SQL inserts", dawsha_db::export::ExportFormat::Sql),
    ] {
        toolbar = toolbar.push(
            ui::btn(look, Kind::Ghost, label)
                .size(Size::Sm)
                .on_press_maybe(app.db.result.as_ref().map(|_| db(DbMsg::Export(format)))),
        );
    }
    let mut content = column![toolbar, results(look, app)].spacing(ui::tokens::SP3);
    if app.db.edit_row.is_some() {
        content = content.push(ui::card(
            look,
            column![
                ui::field(
                    look,
                    "null or 12 are read as JSON values",
                    app.db.edit_value.as_str()
                )
                .label(format!("New value for {}", app.db.edit_column))
                .mono()
                .on_input(|value| db(DbMsg::CellValue(value))),
                row![
                    iced::widget::Space::new().width(Length::Fill),
                    ui::btn(look, Kind::Default, "Discard").on_press(db(DbMsg::DiscardCell)),
                    ui::btn(look, Kind::Primary, "Save cell").on_press(run(DbOp::SaveCell)),
                ]
                .spacing(ui::tokens::SP2)
                .wrap(),
            ]
            .spacing(ui::tokens::SP3),
        ));
    }
    content.into()
}

fn results<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    if let Some((operation @ (DbOp::Query | DbOp::Explain | DbOp::Preview), error)) =
        app.db.document_error.as_ref()
    {
        let retry = operation.clone();
        return ui::error_block(
            look,
            "The database document could not be loaded",
            "Check the connection and try again.",
            Some(error.clone()),
            vec![ui::btn(look, Kind::Default, "Retry")
                .on_press(run(retry))
                .into()],
        );
    }
    if let Some(plan) = app.db.plan.as_ref() {
        return ui::card(
            look,
            iced::widget::scrollable(ui::t(look, Role::MonoSm, plan.clone()))
                .height(Length::Fixed(260.0)),
        )
        .into();
    }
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
    let mut rows = column![];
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
                "NULL".to_string()
            } else {
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_string)
            };
            line = line.push(ui::data_cell_aligned(
                look,
                shown,
                null,
                width,
                value.is_number(),
                (!app.db.busy).then_some(if can_edit {
                    db(DbMsg::EditCell(row_index, column))
                } else {
                    db(DbMsg::InspectCell(column, value.to_string()))
                }),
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
        ui::table_frame(
            look,
            ui::sticky_table(look, header, rows, Length::Fixed(360.0))
        ),
        pager,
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
