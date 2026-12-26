//! The database pane beside the terminals: a pane's frame and header around the one database state, with the stages
//! before a table is shown.

use super::{beside_doc, context, db, dialogs, menus, BAR};
use crate::app::db::{BesideMsg, DbMenu, DbMsg, DocKind, Down};
use crate::app::{App, Msg};
use crate::layout::Rect;
use crate::theme::Palette;
use crate::ui::overlay::Place;
use crate::ui::pane::{Edge, Ring, PANE_HEADER};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column, container, Space};
use iced::{Element, Length, Size};

fn beside(message: BesideMsg) -> Msg {
    db(DbMsg::Beside(message))
}

/// The pane, as large as `rect`.
pub(in crate::view) fn pane(app: &App, p: Palette, rect: Rect) -> Element<'_, Msg> {
    let look = Look::new(p);
    if let Some(down) = app.db.pane.down.as_ref() {
        return offline(&look, app, down, rect);
    }
    let area = Size::new(rect.w, (rect.h - PANE_HEADER).max(1.0));
    let layered = context::layer(
        &look,
        app,
        menus::layer(&look, app, body(&look, app, area), place(app, area)),
        context::Origin {
            left: 0.0,
            top: 2.0 * BAR,
        },
        area,
    );
    let inside = ui::context_area(layered, |point, _| db(DbMsg::ContextAt(point.x, point.y)));
    let ring = if crate::app::db::beside::has_keys(app) {
        Ring::Focused
    } else {
        Ring::Rest
    };
    let framed = ui::pane_frame(
        &look,
        Edge {
            ring,
            joined: (false, false),
        },
        header(&look, app, rect.w),
        container(inside)
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        (rect.w, rect.h),
        crate::app::background::shown_dim(app),
    );
    iced::widget::mouse_area(framed)
        .on_press(beside(BesideMsg::Focus))
        .into()
}

/// The height of the line that says the database did not connect.
const LINE: f32 = 40.0;

/// The pane while its database does not connect: its header, one line, and the full error under Details.
fn offline<'a>(look: &Look, app: &'a App, down: &'a Down, rect: Rect) -> Element<'a, Msg> {
    let trying = app.db.exploring;
    let (title, sentence) = if trying {
        ("Connecting…", "")
    } else {
        (
            "Could not connect.",
            why(app.db.engine(), down.error.as_str()),
        )
    };
    let retry = ui::btn(look, Kind::Default, "Retry")
        .size(ui::Size::Sm)
        .on_press_maybe((!trying).then(|| db(DbMsg::RefreshTables)));
    let details = ui::btn(look, Kind::Ghost, "Details")
        .size(ui::Size::Sm)
        .on_press(beside(BesideMsg::Details));
    let line = container(ui::error_line(
        look,
        title,
        sentence,
        vec![retry.into(), details.into()],
    ))
    .height(Length::Fixed(LINE))
    .align_y(iced::alignment::Vertical::Center)
    .padding([0.0, ui::tokens::SP3]);
    let mut body = column![line];
    if app.db.pane.details {
        let error = ui::error_detail(look, down.error.as_str());
        body = body.push(
            container(error)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 0.0,
                    right: ui::tokens::SP3,
                    bottom: ui::tokens::SP2,
                    left: ui::tokens::SP3,
                }),
        );
    }
    let ring = if crate::app::db::beside::has_keys(app) {
        Ring::Focused
    } else {
        Ring::Rest
    };
    let framed = ui::pane_frame(
        look,
        Edge {
            ring,
            joined: (false, false),
        },
        header(look, app, rect.w),
        body.width(Length::Fill).height(Length::Fill).into(),
        (rect.w, rect.h),
        crate::app::background::shown_dim(app),
    );
    let pressable = iced::widget::mouse_area(framed).on_press(beside(BesideMsg::Focus));
    ui::fold::fold_panel(pressable, Some(down.since))
}

/// The short reason beside "Could not connect."; the error itself stays under Details.
fn why(engine: &str, error: &str) -> &'static str {
    let error = error.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|word| error.contains(word));
    if engine == "sqlite" {
        "The database file could not be opened."
    } else if any(&[
        "password",
        "login failed",
        "authentication",
        "access denied",
    ]) {
        "The sign-in was refused."
    } else if any(&[
        "nothing answers",
        "timed out",
        "timeout",
        "refused",
        "unreachable",
        "resolve",
        "no such host",
        "network",
    ]) {
        "Nothing answers at this host and port."
    } else {
        "Details has the reason."
    }
}

/// The dialogs of the database state over the whole window, while the pane is what shows it.
pub(in crate::view) fn dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let state = &app.db;
    let open = state.confirm.is_some()
        || state.save_dialog.is_some()
        || state.inspect.is_some()
        || state.discovery_open
        || state.connection_dialog_open;
    (open && crate::app::db::beside::open_here(app))
        .then(|| dialogs::layer(&Look::new(p), app, Space::new().into()))
}

/// The switch at the top of a column the pane shares with the docked panel.
pub(in crate::view) fn switch<'a>(app: &App, p: Palette, width: f32) -> Element<'a, Msg> {
    let look = Look::new(p);
    let front = app.columns().db_front;
    let panel = match app.panel.tab {
        crate::panel::PanelTab::Timeline => "Timeline",
        _ => "In this chat",
    };
    // The dot says an agent showed something there while the other side was in front.
    let database = if app.db.pane.dot && !front {
        "Database •"
    } else {
        "Database"
    };
    let segment = |label: &str, icon, selected: bool, database: bool| ui::segmented::Segment {
        lead: Some(icon),
        ..ui::segment(label, selected, beside(BesideMsg::Front(database)))
    };
    let both = ui::segmented(
        &look,
        ui::SegStyle::Quiet,
        false,
        vec![
            segment(database, icons::DATABASE, front, true),
            segment(panel, icons::INVENTORY, !front, false),
        ],
    );
    container(both)
        .width(Length::Fixed(width))
        .height(Length::Fixed(crate::app::db::SWITCH - crate::theme::GAP))
        .center_x(Length::Fixed(width))
        .into()
}

/// Where each menu opens inside the pane's body.
fn place(app: &App, area: Size) -> impl Fn(DbMenu) -> Place {
    let sessions = crate::app::db::ask_sessions(app).len();
    move |menu| {
        let right = |top: f32| Place::Right {
            top,
            right: ui::tokens::SP2,
        };
        let left = |top: f32, left: f32| Place::Left { top, left };
        match menu {
            DbMenu::Pane | DbMenu::PaneMove | DbMenu::Agent => right(0.0),
            DbMenu::Export => right(BAR),
            DbMenu::Saved => left(2.0 * BAR, ui::tokens::SP3),
            DbMenu::History => left(2.0 * BAR, (area.width - 380.0 - ui::tokens::SP3).max(0.0)),
            DbMenu::Put => {
                // Above the button at the pane's foot.
                let height = 48.0 + 34.0 * f32::from(u8::try_from(sessions).unwrap_or(u8::MAX));
                left(
                    (area.height - beside_doc::FOOT - height).max(0.0),
                    ui::tokens::SP3,
                )
            }
            DbMenu::Tables | DbMenu::Connections | DbMenu::Database | DbMenu::Schema => {
                left(BAR, ui::tokens::SP3)
            }
        }
    }
}

fn header<'a>(look: &Look, app: &'a App, width: f32) -> Element<'a, Msg> {
    let ready = app.db.connection().is_some() && !app.db.pane.choosing;
    let number = app.db_pane_number();
    let (name, engine) = if ready {
        let engine = menus::engine_name(app.db.engine());
        (app.db.connection_text("name"), engine)
    } else {
        ("Database", "")
    };
    let focused = crate::app::db::beside::has_keys(app);
    let buttons = 3.0 * 28.0 + 4.0 * ui::tokens::SP2 + ui::tokens::ICON_XL + ui::tokens::SP3;
    let room = (width - buttons - ui::text_width(engine, Role::Caption, None)).max(40.0);
    let title = ui::fit_width(&format!("{number} · {name}"), room, Role::CardTitle, None);
    let mark = container(ui::icon_ink(
        look,
        icons::DATABASE,
        ui::tokens::ICON_MD,
        Ink::Text2,
    ))
    .center_x(Length::Fixed(ui::tokens::ICON_XL))
    .center_y(Length::Fixed(ui::tokens::ICON_XL));
    let lead: Vec<Element<'a, Msg>> = vec![
        mark.into(),
        ui::pane_title(look, focused, title).into(),
        ui::tc(look, Role::Caption, Ink::Text3, engine).into(),
    ];
    let large = app.db_beside.as_ref().is_some_and(|pane| pane.large);
    let mut trailing: Vec<Element<'a, Msg>> = Vec::new();
    if !app.panes.is_empty() {
        let (icon, tip) = if large {
            (icons::RESTORE, "Make small again")
        } else {
            (icons::MAXIMIZE, "Make large")
        };
        trailing.push(ui::icon_btn(
            look,
            icon,
            tip,
            IconSize::Md,
            false,
            Some(beside(BesideMsg::Large)),
        ));
    }
    let open = matches!(app.db.menu, Some(DbMenu::Pane | DbMenu::PaneMove));
    let more = ui::icon_btn_menu(
        look,
        icons::MORE,
        "Pane actions",
        IconSize::Md,
        open,
        Some(db(DbMsg::Menu((!open).then_some(DbMenu::Pane)))),
    );
    // A row has no room for its menu inside it, so there the menu floats over the window.
    if app.db.pane.down.is_some() {
        let items = match app.db.menu {
            Some(DbMenu::Pane) => Some(super::beside_menus::pane(look, app)),
            Some(DbMenu::PaneMove) => Some(super::beside_menus::sides(look, app)),
            _ => None,
        };
        let menu = items.map(|items| ui::menu(look, 240.0, items));
        trailing.push(ui::anchored(more, menu, db(DbMsg::Menu(None))));
    } else {
        trailing.push(more);
    }
    trailing.push(ui::icon_btn(
        look,
        icons::CLOSE,
        "Close pane",
        IconSize::Md,
        false,
        Some(beside(BesideMsg::Close)),
    ));
    ui::pane_header(false, lead, trailing)
}

fn centred<'a>(content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content)
        .center(Length::Fill)
        .padding(ui::tokens::SP4)
        .into()
}

/// What is under the header: the stage the pane is at, or the shown document. An agent's question shows in both.
fn body<'a>(look: &Look, app: &'a App, area: Size) -> Element<'a, Msg> {
    let strip = super::agent_strip::strip(look, app);
    if let Some(stage) = stage(look, app) {
        return column![]
            .push(strip)
            .push(stage)
            .height(Length::Fill)
            .into();
    }
    let shown = app.db.active_doc();
    let mut parts = column![beside_doc::bar(look, app, shown, area.width)].push(strip);
    if let Some(agent) = app.db.pane.stale.as_deref() {
        parts = parts.push(beside_doc::stale(look, agent));
    }
    let content = match shown {
        Some(doc) if matches!(doc.kind, DocKind::Table { .. }) => beside_doc::table(look, app, doc),
        Some(doc) => beside_doc::query(look, app, doc),
        None => beside_doc::start(look, app),
    };
    parts.push(content).height(Length::Fill).into()
}

/// What stands in the pane while there is no connection to show.
fn stage<'a>(look: &Look, app: &'a App) -> Option<Element<'a, Msg>> {
    let state = &app.db;
    if let Some(error) = state.load_error.as_ref() {
        return Some(centred(ui::error_block(
            look,
            "Connections could not be loaded",
            "Nothing was changed. Repair or move the file, then try again.",
            Some(error.clone()),
            vec![ui::btn(look, Kind::Default, "Retry")
                .on_press(db(DbMsg::Load))
                .into()],
        )));
    }
    if !state.loaded {
        return Some(centred(ui::loading(look, "Loading…")));
    }
    if state.connections.is_empty() {
        return Some(centred(
            column![
                ui::t(
                    look,
                    Role::Body,
                    "This project has no database connection yet."
                ),
                ui::btn(look, Kind::Primary, "Add a connection")
                    .icon(icons::PLUS)
                    .on_press(db(DbMsg::OpenForm)),
            ]
            .spacing(ui::tokens::SP3)
            .align_x(iced::Alignment::Center),
        ));
    }
    if state.pane.choosing {
        return Some(which(look, app));
    }
    let shown = state.active_doc();
    if let (Some(error), None) = (state.explorer_error.as_ref(), shown) {
        return Some(centred(ui::error_block(
            look,
            "The explorer could not be loaded",
            "Check the connection and try again.",
            Some(error.clone()),
            vec![ui::btn(look, Kind::Default, "Retry")
                .on_press(db(DbMsg::RefreshTables))
                .into()],
        )));
    }
    None
}

/// "Which database?": the saved connections, by name and engine only.
fn which<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let mut list = column![ui::t(look, Role::SectionTitle, "Which database?")]
        .spacing(ui::tokens::SP1)
        .max_width(360.0);
    for value in &app.db.connections {
        let id = value["id"].as_str().unwrap_or_default().to_owned();
        let name = value["name"].as_str().unwrap_or("Connection");
        let engine = menus::engine_name(value["engine"].as_str().unwrap_or_default());
        list = list.push(
            ui::list_row(look, ui::fit_text(name, 36))
                .light()
                .lead(ui::Lead::Icon(icons::DATABASE))
                .secondary(engine)
                .on_press(beside(BesideMsg::Connection(id))),
        );
    }
    container(ui::scroll(look, list))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(ui::tokens::SP4)
        .align_x(iced::alignment::Horizontal::Center)
        .into()
}
