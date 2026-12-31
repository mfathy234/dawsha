//! A query's document: one bar, the SQL editor, the splitter and the result.

use super::{db, grid, table};
use crate::app::db::{DbMenu, DbMsg, Doc, GridMsg};
use crate::app::{App, Msg};
use crate::ui::grid::well;
use crate::ui::{self, icons, Kind, Look, Role, Size};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

/// What the bars, the result and its foot need of the window's height.
const ROOM_BELOW_EDITOR: f32 = 640.0;

/// The query document.
pub(super) fn document<'a>(look: &Look, app: &'a App, doc: &'a Doc) -> Element<'a, Msg> {
    // A low window keeps a few rows of the result in sight.
    let most = (app.window.height - ROOM_BELOW_EDITOR).max(90.0);
    let height = app.db.query_editor_height.min(most);
    let editor = ui::sql::sql_editor(
        look,
        &doc.editor,
        ui::sql::SqlView {
            id: iced::widget::Id::new("db-sql"),
            scroll: iced::widget::Id::from(format!("db-sql-scroll-{}", doc.id)),
            height,
            offset: doc.editor_scroll,
        },
        |action| db(DbMsg::Edit(action)),
        |offset| db(DbMsg::EditorScrolled(offset)),
        db(DbMsg::Run),
    );
    let mut body = column![
        editor,
        ui::height_grip(look, height, |height| { db(DbMsg::ResizeEditor(height)) }),
    ]
    .spacing(ui::tokens::SP1);
    if let Some(notice) = &doc.notice {
        body = body.push(ui::callout(
            look,
            ui::Severity::Info,
            format!("Editing is off. {notice}"),
            None,
        ));
    }
    body = body.push(result(look, doc));
    if doc.edits.is_some() {
        body = table::changes(look, app, doc, body);
    }
    body = body.push(table::status(look, doc));
    column![
        bar(look, app, doc),
        container(body)
            .padding([0.0, ui::tokens::SP3])
            .height(Length::Fill)
    ]
    .height(Length::Fill)
    .into()
}

/// Below this width Saved, History and Export show as icons, so nothing in the bar is cut off.
const NARROW_BAR: f32 = 640.0;

fn bar<'a>(look: &Look, app: &'a App, doc: &'a Doc) -> Element<'a, Msg> {
    let look = *look;
    container(iced::widget::responsive(move |size| {
        bar_at(&look, app, doc, size.width < NARROW_BAR)
    }))
    .height(Length::Fixed(super::BAR))
    .into()
}

fn bar_at<'a>(look: &Look, app: &'a App, doc: &'a Doc, narrow: bool) -> Element<'a, Msg> {
    let ready = !doc.editor.text().trim().is_empty() && doc.running.is_none();
    let run = if doc.running.is_some() {
        ui::btn(look, Kind::Default, "Stop")
            .size(Size::Sm)
            .on_press(db(DbMsg::Stop))
    } else {
        ui::btn(look, Kind::Primary, "Run")
            .size(Size::Sm)
            .icon(icons::PLAY)
            .on_press_maybe(ready.then_some(db(DbMsg::Run)))
    };
    let menu = |label: &'static str, icon, menu: DbMenu| -> Element<'a, Msg> {
        let open = db(DbMsg::Menu(Some(menu)));
        if narrow {
            let shown = app.db.menu == Some(menu);
            return ui::icon_btn_menu(look, icon, label, ui::IconSize::Md, shown, Some(open));
        }
        ui::btn(look, Kind::Default, label)
            .size(Size::Sm)
            .icon(icon)
            .on_press(open)
            .into()
    };
    let note = if app.db.read_only() {
        "Read only: writes are refused"
    } else {
        "Writes ask first"
    };
    let mut line = row![run];
    if app.db.engine() != "redis" {
        line = line.push(
            ui::btn(look, Kind::Ghost, "Explain")
                .size(Size::Sm)
                .on_press_maybe(ready.then_some(db(DbMsg::Explain))),
        );
    }
    line = line
        .push(menu("Saved", icons::FILE, DbMenu::Saved))
        .push(menu("History", icons::HISTORY, DbMenu::History))
        .push(note_line(look, note))
        .push(Space::new().width(Length::Fixed(0.0)));
    let line = line
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    let mut line = line;
    if doc.edits.is_some() {
        line = line.push(
            ui::btn(look, Kind::Default, "Add row")
                .size(Size::Sm)
                .on_press(db(DbMsg::Grid(GridMsg::AddRow))),
        );
    }
    let line = line.push(if narrow {
        let export = doc
            .result
            .as_ref()
            .filter(|result| !result.columns.is_empty())
            .map(|_| db(DbMsg::Menu(Some(DbMenu::Export))));
        let shown = app.db.menu == Some(DbMenu::Export);
        ui::icon_btn_menu(
            look,
            icons::DOWNLOAD,
            "Export…",
            ui::IconSize::Md,
            shown,
            export,
        )
    } else {
        table::export_button(look, doc)
    });
    container(line)
        .height(Length::Fixed(super::BAR))
        .padding([0.0, ui::tokens::SP3])
        .align_y(iced::Alignment::Center)
        .into()
}

/// The note about writes, left out whole when the bar has no room for it.
fn note_line<'a>(look: &Look, note: &'static str) -> Element<'a, Msg> {
    let look = *look;
    iced::widget::responsive(move |size| {
        if ui::text_width(note, Role::Caption, None) <= size.width {
            ui::t(&look, Role::Caption, note).into()
        } else {
            Space::new().into()
        }
    })
    .width(Length::Fill)
    .height(Length::Fixed(14.0))
    .into()
}

fn result<'a>(look: &Look, doc: &'a Doc) -> Element<'a, Msg> {
    let filled = |content: Element<'a, Msg>| container(content).height(Length::Fill).into();
    if let Some(error) = &doc.error {
        return filled(ui::scroll(
            look,
            ui::error_block(
                look,
                error.title,
                error.message.clone(),
                None,
                vec![ui::btn(look, Kind::Default, "Ask agent about error")
                    .size(Size::Sm)
                    .on_press(db(DbMsg::AskError))
                    .into()],
            ),
        ));
    }
    if let Some(plan) = &doc.plan {
        return filled(ui::scroll(
            look,
            column![
                ui::t(look, Role::CardTitle, "Execution plan"),
                well(look, ui::t(look, Role::MonoSm, plan.clone())),
            ]
            .spacing(ui::tokens::SP2),
        ));
    }
    match &doc.result {
        Some(result) if !result.columns.is_empty() => grid::view(look, doc),
        _ if doc.running.is_some() => filled(ui::loading(look, "Running…")),
        _ => Space::new().height(Length::Fill).into(),
    }
}
