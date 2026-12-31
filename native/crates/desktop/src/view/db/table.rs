//! A table's document: its bar, the grid, the pending changes and the status line.

use super::{db, grid};
use crate::app::db::{DbMenu, DbMsg, Doc, GridMsg, Mode};
use crate::app::{App, Msg};
use crate::ui::grid::{failed, pending, well};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length};

fn act(message: GridMsg) -> Msg {
    db(DbMsg::Grid(message))
}

/// The table document.
pub(super) fn document<'a>(look: &Look, app: &'a App, doc: &'a Doc) -> Element<'a, Msg> {
    let mut body = column![].spacing(ui::tokens::SP2);
    if let Some(notice) = &doc.notice {
        body = body.push(ui::callout(
            look,
            ui::Severity::Info,
            format!("Editing is off. {notice}"),
            None,
        ));
    }
    body = body.push(match doc.mode {
        Mode::Data => data(look, doc),
        Mode::Columns => grid::columns(look, doc),
    });
    if doc.mode == Mode::Data {
        body = changes(look, app, doc, body);
    }
    body = body.push(status(look, doc));
    column![
        bar_area(look, app, doc),
        container(body)
            .padding([0.0, ui::tokens::SP3])
            .height(Length::Fill)
    ]
    .spacing(0)
    .height(Length::Fill)
    .into()
}

pub(super) fn data<'a>(look: &Look, doc: &'a Doc) -> Element<'a, Msg> {
    if let Some(error) = &doc.error {
        return container(ui::error_block(
            look,
            error.title,
            "Check the connection and try again.",
            Some(error.message.clone()),
            vec![ui::btn(look, Kind::Default, "Retry")
                .on_press(act(GridMsg::Reload))
                .into()],
        ))
        .height(Length::Fill)
        .into();
    }
    if doc.result.is_none() {
        return container(ui::loading(look, "Loading…"))
            .center(Length::Fill)
            .into();
    }
    grid::view(look, doc)
}

/// The export button both kinds of document end their bar with.
pub(super) fn export_button<'a>(look: &Look, doc: &Doc) -> Element<'a, Msg> {
    ui::btn(look, Kind::Default, "Export…")
        .size(Size::Sm)
        .icon(icons::DOWNLOAD)
        .on_press_maybe(
            doc.result
                .as_ref()
                .filter(|result| !result.columns.is_empty())
                .map(|_| db(DbMsg::Menu(Some(DbMenu::Export)))),
        )
        .into()
}

/// Below this width Query and Export show as icons, so the bar stays one line.
const NARROW_BAR: f32 = 620.0;

fn bar_area<'a>(look: &Look, app: &'a App, doc: &'a Doc) -> Element<'a, Msg> {
    let look = *look;
    container(responsive(move |size| {
        bar(&look, app, doc, size.width < NARROW_BAR)
    }))
    .height(Length::Fixed(super::BAR))
    .into()
}

fn bar<'a>(look: &Look, app: &'a App, doc: &'a Doc, narrow: bool) -> Element<'a, Msg> {
    let modes: Element<'a, Msg> = if app.db.engine() == "redis" {
        doc.redis.as_ref().map_or_else(
            || Space::new().into(),
            |info| {
                ui::chip(look, ui::Tone::Muted, info.kind.name())
                    .size(ui::ChipSize::Sm)
                    .into()
            },
        )
    } else {
        ui::segmented(
            look,
            ui::SegStyle::Quiet,
            true,
            vec![
                ui::segment(
                    "Data",
                    doc.mode == Mode::Data,
                    act(GridMsg::Mode(Mode::Data)),
                ),
                ui::segment(
                    "Columns",
                    doc.mode == Mode::Columns,
                    act(GridMsg::Mode(Mode::Columns)),
                ),
            ],
        )
        .into()
    };
    let filter = container(
        container(
            ui::field(look, "Filter rows", doc.grid.filter.as_str())
                .search()
                .compact()
                .on_input(|value| act(GridMsg::Filter(value))),
        )
        .max_width(240.0),
    )
    .width(Length::Fill);
    // The filter narrows the rows, so the column list goes without it.
    let filter: Element<'a, Msg> = if doc.mode == Mode::Columns {
        Space::new().width(Length::Fill).into()
    } else {
        filter.into()
    };
    let mut line = row![
        modes,
        filter,
        ui::icon_btn(
            look,
            icons::REFRESH,
            "Reload rows",
            IconSize::Md,
            false,
            (doc.running.is_none()).then_some(act(GridMsg::Reload)),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if doc.edits.as_ref().is_some_and(|edits| edits.adds_rows()) {
        line = line.push(
            ui::btn(look, Kind::Default, "Add row")
                .size(Size::Sm)
                .on_press(act(GridMsg::AddRow)),
        );
    } else if app.db.read_only() && doc.notice.is_none() {
        line = line.push(read_only_button(look));
    }
    let query = db(DbMsg::QueryTable);
    let export = doc
        .result
        .as_ref()
        .map(|_| db(DbMsg::Menu(Some(DbMenu::Export))));
    if app.db.engine() != "mongodb" {
        line = line.push(if narrow {
            ui::icon_btn(
                look,
                icons::TERMINAL,
                "Query",
                IconSize::Md,
                false,
                Some(query),
            )
        } else {
            ui::btn(look, Kind::Default, "Query")
                .size(Size::Sm)
                .icon(icons::TERMINAL)
                .on_press(query)
                .into()
        });
    }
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
        export_button(look, doc)
    });
    container(line)
        .height(Length::Fixed(super::BAR))
        .padding([0.0, ui::tokens::SP3])
        .align_y(iced::Alignment::Center)
        .into()
}

pub(super) fn read_only_button<'a>(look: &Look) -> Element<'a, Msg> {
    ui::tip_on(
        look,
        ui::btn(look, Kind::Ghost, "Read only")
            .size(Size::Sm)
            .icon(icons::LOCK)
            .on_press(db(DbMsg::ReadOnly(false))),
        "This connection is read only. Press to allow changes.",
    )
}

pub(super) fn changes<'a>(
    look: &Look,
    app: &'a App,
    doc: &'a Doc,
    mut body: iced::widget::Column<'a, Msg>,
) -> iced::widget::Column<'a, Msg> {
    let count = doc.pending();
    if let Some(error) = &doc.save_error {
        body = body.push(failed(
            look,
            column![
                ui::tc(look, Role::Label, Ink::Danger, "Save failed. Nothing was changed."),
                ui::tc(look, Role::MonoSm, Ink::Text2, error.clone()),
                ui::t(
                    look,
                    Role::Secondary,
                    "Your changes are still here. Fix the highlighted row and save again, or discard them."
                ),
            ]
            .spacing(2),
        ));
    }
    if count == 0 {
        if doc.edits.is_some() {
            body = body.push(ui::t(
                look,
                Role::Secondary,
                "Double click a cell to change it. Changes are held here until you save.",
            ));
        }
        return body;
    }
    let summary = doc.edits.as_ref().map_or_else(String::new, |e| e.summary());
    let (look_at, saving, show_sql, redis) = (
        *look,
        doc.saving,
        app.db.show_sql,
        app.db.engine() == "redis",
    );
    body = body.push(pending(
        look,
        responsive(move |size| {
            pending_bar(
                &look_at,
                count,
                summary.clone(),
                (saving, show_sql, redis),
                size.width,
            )
        })
        .height(Length::Shrink),
    ));
    if app.db.show_sql {
        let lines = doc
            .previews
            .iter()
            .fold(column![].spacing(2), |lines, (sql, ok)| {
                lines.push(ui::sql_highlight::preview(look, sql, !*ok))
            });
        body = body.push(well(
            look,
            container(ui::scroll(look, lines))
                .height(Length::Shrink)
                .max_height(110.0),
        ));
    }
    body
}

/// Below this width Save takes a line of its own, as in Dawsha 1.
const NARROW_PENDING: f32 = 520.0;
/// Below this width the three actions cannot share a line with the count.
const TIGHT_PENDING: f32 = 400.0;

/// What is pending, in words, and what can be done about it.
fn pending_bar<'a>(
    look: &Look,
    count: usize,
    summary: String,
    (saving, show_sql, redis): (bool, bool, bool),
    width: f32,
) -> Element<'a, Msg> {
    let noun = if count == 1 { "change" } else { "changes" };
    let save: Element<'a, Msg> =
        ui::btn(look, Kind::Primary, if saving { "Saving…" } else { "Save" })
            .size(Size::Sm)
            .hint("Ctrl+S")
            .on_press_maybe((!saving).then_some(act(GridMsg::Save)))
            .into();
    let words = row![
        ui::t(look, Role::CardTitle, format!("{count} pending {noun}")),
        container(ui::tip_on(
            look,
            ui::t(look, Role::Secondary, summary.clone()),
            summary
        ))
        .width(Length::Fill)
        .height(Length::Fixed(16.0))
        .clip(true),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let check = ui::check(
        look,
        if redis { "Show commands" } else { "Show SQL" },
        show_sql,
        |on| act(GridMsg::ShowSql(on)),
    );
    let discard: Element<'a, Msg> = ui::btn(look, Kind::Ghost, "Discard")
        .size(Size::Sm)
        .on_press_maybe((!saving).then_some(act(GridMsg::Discard)))
        .into();
    let line = |content: iced::widget::Row<'a, Msg>| {
        content
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center)
    };
    if width < TIGHT_PENDING {
        column![words, line(row![check, discard]), save]
            .spacing(ui::tokens::SP2)
            .into()
    } else if width < NARROW_PENDING {
        column![line(row![words, check, discard]), save]
            .spacing(ui::tokens::SP2)
            .into()
    } else {
        line(row![words, check, discard, save]).into()
    }
}

/// "8 rows · 1 ms · … · FullName: Omar Haddad".
pub(super) fn status<'a>(look: &Look, doc: &'a Doc) -> Element<'a, Msg> {
    let mut text = doc.note.clone().unwrap_or_else(|| doc.summary.clone());
    let columns = doc.result.as_ref().map(|r| &r.columns);
    if let (Some((row, column)), Some(columns)) = (doc.grid.picked, columns) {
        if let Some(name) = columns.get(column) {
            let value = doc.value(row, column);
            let value = if value.is_null() {
                "NULL".to_owned()
            } else {
                ui::fit_text(&dawsha_db::grid::cell_text(&value).replace('\n', " "), 60)
            };
            text = format!("{text} · {name}: {value}");
        }
    }
    container(ui::t(look, Role::Secondary, text))
        .height(Length::Fixed(24.0))
        .width(Length::Fill)
        .clip(true)
        .into()
}
