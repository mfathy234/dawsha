//! The name in the pane's header, and the popup it opens: every saved server with its databases.

use super::menus::engine_name;
use super::{beside, db};
use crate::app::db::{
    current_database, pick_lines, BesideMsg, DbMenu, DbMsg, PickLine, PickMsg, PickRow, PICK_FIELD,
    PICK_HEIGHT, PICK_LIST, PICK_ROW,
};
use crate::app::{App, Msg};
use crate::ui::menu::menu_hit;
use crate::ui::palette::keycaps;
use crate::ui::tokens::{ICON_MD, ICON_SM, SP1, SP2};
use crate::ui::{self, icons, Ink, Kind, Lead, Look, Role};
use iced::widget::{container, row, Column, Space};
use iced::{Alignment, Element, Length};

const WIDTH: f32 = 320.0;
/// The width of a row without its padding.
const INSIDE: f32 = WIDTH - 2.0 * SP1 - 2.0 * SP2;
/// Where a database's name starts: under its server's name.
const INDENT: f32 = ICON_SM + ICON_MD + 2.0 * SP2;

fn pick(message: PickMsg) -> Msg {
    db(DbMsg::Beside(BesideMsg::Pick(message)))
}

/// "3 · Shop server / shop_test" as a button, with the popup under it while it is open. Before any server is saved it
/// is plain words.
pub(super) fn title<'a>(
    look: &Look,
    app: &'a App,
    name: &str,
    ready: bool,
    focused: bool,
    room: f32,
) -> Element<'a, Msg> {
    if app.db.connections.is_empty() {
        let name = ui::fit_width(name, room, Role::Name, None);
        return ui::pane_title(look, focused, name).into();
    }
    let database = if ready { current_database(&app.db) } else { "" };
    let wide = |text: &str| ui::text_width(text, Role::Name, None);
    let room = room - 2.0 * SP2 - ICON_SM - SP2;
    let mut face = row![].spacing(SP2).align_y(Alignment::Center);
    if database.is_empty() {
        let name = ui::fit_width(name, room, Role::Name, None);
        face = face.push(ui::pane_title(look, focused, name));
    } else {
        // The database keeps its name for as long as the server keeps a third of the room.
        let room = room - wide("/") - 2.0 * SP2;
        let server = wide(name).min((room / 3.0).max(room - wide(database)));
        let database = ui::fit_width(database, room - server, Role::Name, None);
        let name = ui::fit_width(name, server, Role::Name, None);
        face = face
            .push(ui::pane_title(look, focused, name))
            .push(ui::t(look, Role::Body, "/"))
            .push(ui::pane_title(look, focused, database));
    }
    let open = app.db.menu == Some(DbMenu::Pick);
    let face = face.push(ui::icon_ink(look, icons::CHEVRON_DOWN, ICON_SM, Ink::Text3));
    let button = ui::content_button(
        look,
        if open { Kind::Default } else { Kind::Ghost },
        container(face).padding([SP1, SP2]),
        pick(PickMsg::Toggle),
    );
    ui::anchored_start(
        button,
        open.then(|| popup(look, app)),
        db(DbMsg::Menu(None)),
    )
}

fn popup<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let query = app.db.pick.query.as_str();
    let typed = !query.trim().is_empty();
    let search = ui::field(look, "Find a server or database", query)
        .search()
        .id(iced::widget::Id::new(PICK_FIELD))
        .on_input(|text| pick(PickMsg::Query(text)))
        .on_submit(pick(PickMsg::Enter));
    let lines = pick_lines(&app.db);
    let mut list = Column::new();
    if lines.is_empty() {
        list = list.push(ui::empty_line(look, "No server or database matches."));
    }
    for item in lines {
        list = list.push(line(look, app, item));
    }
    let mut items = vec![
        search.into(),
        ui::scroll_fit_named(look, PICK_LIST, list, PICK_HEIGHT),
        ui::menu_separator(look),
    ];
    if typed {
        items.push(hint(look));
    } else {
        for (icon, label, message) in [
            (icons::PLUS, "New connection", DbMsg::OpenForm),
            (
                icons::MONITOR,
                crate::system_words::on("Find databases on this PC", "Find databases on this Mac"),
                DbMsg::Discover,
            ),
        ] {
            items.push(ui::menu_item(
                look,
                Lead::Icon(icon),
                label,
                None,
                false,
                Some(db(message)),
            ));
        }
    }
    ui::menu(look, WIDTH, items)
}

fn hint<'a>(look: &Look) -> Element<'a, Msg> {
    let word = |word: &'static str| ui::tc(look, Role::Caption, Ink::Text3, word);
    container(
        row![
            keycaps(look, "ArrowUp+ArrowDown"),
            word("move"),
            keycaps(look, "Enter"),
            word("open"),
            keycaps(look, "Esc"),
            word("close"),
        ]
        .spacing(SP2)
        .align_y(Alignment::Center),
    )
    .padding([SP1, SP2])
    .into()
}

fn name<'a>(look: &Look, text: &str, hits: &[usize], room: f32) -> Element<'a, Msg> {
    let shown = ui::fit_width(text, room, Role::Label, None);
    if hits.is_empty() {
        return ui::t(look, Role::Label, ui::isolate(&shown)).into();
    }
    // A cut name ends in "…", which is never a match.
    let kept = shown.chars().count() - usize::from(shown != text);
    let hits: Vec<usize> = hits.iter().copied().filter(|at| *at < kept).collect();
    ui::palette::matched_in(look, Role::Label, &shown, &hits)
}

/// A line that is not a choice, where a database's name would be.
fn told<'a>(face: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    let inset = iced::Padding {
        right: SP2,
        left: SP2 + ICON_SM + SP2,
        ..iced::Padding::ZERO
    };
    container(face)
        .width(Length::Fill)
        .height(Length::Fixed(PICK_ROW))
        .padding(inset)
        .align_y(Alignment::Center)
        .into()
}

fn line<'a>(look: &Look, app: &App, item: PickLine) -> Element<'a, Msg> {
    match item {
        PickLine::Row {
            row: chosen,
            name: text,
            engine,
            open,
            current,
            hits,
        } => {
            let lit = app.db.pick.lit.as_ref() == Some(&chosen);
            let face = match &chosen {
                PickRow::Server(_) => server(look, &text, &engine, (open, current), &hits),
                PickRow::Database(..) => database(look, &text, current, &hits),
            };
            menu_hit(look, face, PICK_ROW, lit, pick(PickMsg::Press(chosen)))
        }
        PickLine::Reading => told(
            row![
                ui::spinner::spinner(look),
                ui::tc(look, Role::Body, Ink::Text3, "Connecting\u{2026}")
            ]
            .spacing(SP2)
            .align_y(Alignment::Center),
        ),
        PickLine::Failed { id, error } => {
            let retry = ui::btn(look, Kind::Ghost, "Retry")
                .size(ui::Size::Sm)
                .on_press(pick(PickMsg::Retry(id)));
            told(
                row![
                    ui::icon_ink(look, icons::CIRCLE_ALERT, ICON_SM, Ink::Danger),
                    ui::tc(look, Role::Body, Ink::Danger, reason(&error)),
                    Space::new().width(Length::Fill),
                    retry,
                ]
                .spacing(SP2)
                .align_y(Alignment::Center),
            )
        }
        PickLine::Empty => told(ui::tc(
            look,
            Role::Body,
            Ink::Text3,
            "No databases you can open.",
        )),
    }
}

/// The failure in a few words; the pane has the full error once the server is used there.
fn reason(error: &str) -> &'static str {
    match beside::why("", error) {
        "Nothing answers at this host and port." => "Nothing answers at this host.",
        "Details has the reason." => "Could not connect.",
        words => words,
    }
}

fn server<'a>(
    look: &Look,
    text: &str,
    engine: &str,
    (open, current): (Option<bool>, bool),
    hits: &[usize],
) -> Element<'a, Msg> {
    let fold: Element<'a, Msg> = match open {
        Some(true) => ui::icon_ink(look, icons::CHEVRON_DOWN, ICON_SM, Ink::Text3),
        Some(false) => ui::icon_ink(look, icons::CHEVRON_RIGHT, ICON_SM, Ink::Text3),
        None => Space::new().width(Length::Fixed(ICON_SM)).into(),
    };
    let ink = if current { Ink::Accent } else { Ink::Text2 };
    let engine = engine_name(engine);
    let room = INSIDE - INDENT - SP2 - ui::text_width(engine, Role::Body, None);
    row![
        fold,
        ui::icon_ink(look, icons::DATABASE, ICON_MD, ink),
        name(look, text, hits, room),
        ui::tc(look, Role::Body, Ink::Text3, engine),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center)
    .into()
}

fn database<'a>(look: &Look, text: &str, current: bool, hits: &[usize]) -> Element<'a, Msg> {
    let room = INSIDE - INDENT - SP2 - ICON_SM;
    let mut face = row![
        Space::new().width(Length::Fixed(INDENT)),
        name(look, text, hits, room),
        Space::new().width(Length::Fill),
    ]
    .align_y(Alignment::Center);
    if current {
        face = face.push(ui::icon_ink(look, icons::CHECK, ICON_SM, Ink::Accent));
    }
    face.into()
}
