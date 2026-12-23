//! The sessions board: a column for each state, filters over them and a peek beside them.

use super::{card, send};
use crate::app::sessions::{SessionsMsg, PEEK_HEAD, PEEK_REPLY};
use crate::app::sidebar;
use crate::app::{App, Msg};
use crate::frame::model::Session;
use crate::frame::project::Project;
use crate::sessions_board::{column as column_of, Column as Lane};
use crate::theme::{Palette, GAP};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length, Padding};

/// The narrowest a column gets before the board scrolls sideways.
const COLUMN_MIN: f32 = 160.0;
const COLUMN_GAP: f32 = 12.0;
/// The narrowest column whose head holds "Close all…" and the usual spacing.
const HEAD_ROOMY: f32 = 200.0;
/// The width of one filter above the columns.
const FILTER: f32 = 150.0;
/// The narrowest board head that holds the title and the filters side by side.
const STACKED: f32 = 600.0;

/// The whole board.
pub(in crate::view) fn board(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let projects = sidebar::projects(app);
    let room = app.window.width - app.sidebar_width();
    let peek = app.peeked().map(|i| (i, app.peek_width()));
    let beside = peek.map_or(0.0, |(_, width)| width + 2.0 * GAP + 2.0);
    // A narrow window shows the peek over the board.
    if let Some((i, _)) = peek.filter(|_| room - beside < 2.0 * COLUMN_MIN) {
        return container(peeked(app, i, p)).padding(GAP).into();
    }
    let board = column![
        head(app, &look, &projects, room - beside),
        lanes(app, &look, &projects, room - beside)
    ]
    .spacing(ui::tokens::SP3)
    .padding(Padding::from([ui::tokens::SP3, ui::tokens::SP2]));
    let Some((i, width)) = peek else {
        return board.into();
    };
    row![
        container(board).width(Length::Fill),
        container(peeked(app, i, p)).width(Length::Fixed(width + 2.0))
    ]
    .spacing(GAP)
    .padding(Padding {
        top: GAP,
        right: GAP,
        bottom: GAP,
        left: 0.0,
    })
    .into()
}

fn choices(first: &str, rest: impl Iterator<Item = (String, String)>) -> Vec<ui::Choice> {
    let all = ui::Choice {
        value: String::new(),
        label: first.to_string(),
    };
    std::iter::once(all)
        .chain(rest.map(|(value, label)| ui::Choice { value, label }))
        .collect()
}

fn head<'a>(app: &'a App, look: &Look, projects: &[Project], room: f32) -> Element<'a, Msg> {
    let hint = "Cards move by themselves as sessions change. Drag a Done card to Reviewed.";
    let title = column![
        ui::t(look, Role::PageTitle, "Board"),
        ui::tc(look, Role::Secondary, Ink::Text3, hint).width(Length::Fill),
    ];
    let project = choices(
        "All projects",
        projects.iter().map(|p| (p.id.clone(), p.name.clone())),
    );
    let mut kinds: Vec<(String, String)> = Vec::new();
    for pane in &app.panes {
        let kind = (pane.kind.label().to_string(), pane.kind.label().to_string());
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    let agent = choices("All agents", kinds.into_iter());
    let filters = row![
        ui::picker::select_field(look, project, &app.sessions.project, FILTER, |v| {
            send(SessionsMsg::Project(v))
        }),
        ui::picker::select_field(look, agent, &app.sessions.agent, FILTER, |v| {
            send(SessionsMsg::Agent(v))
        }),
    ]
    .spacing(ui::tokens::SP2);
    let pad = Padding::from([0.0, ui::tokens::SP2]);
    // Beside the peek the filters move under the title, so the words keep their width.
    if room < STACKED {
        return column![title, filters]
            .spacing(ui::tokens::SP2)
            .padding(pad)
            .into();
    }
    row![container(title).width(Length::Fill), filters]
        .spacing(ui::tokens::SP3)
        .padding(pad)
        .align_y(Alignment::Center)
        .into()
}

fn shown(app: &App, session: &Session) -> bool {
    let state = &app.sessions;
    (state.project.is_empty() || state.project == session.project)
        && (state.agent.is_empty()
            || app
                .panes
                .get(session.pane)
                .is_some_and(|p| p.kind.label() == state.agent))
}

/// The cards on screen, column by column, as session ids.
pub(in crate::view) fn columns(app: &App) -> Vec<Vec<u64>> {
    let sessions: Vec<Session> = sidebar::sessions(app)
        .into_iter()
        .filter(|s| shown(app, s))
        .filter(|s| app.awake(s.pane))
        .collect();
    Lane::ALL
        .iter()
        .map(|lane| {
            let mine = sessions.iter().filter(|s| column_of(s.state) == *lane);
            mine.map(|s| s.id).collect()
        })
        .collect()
}

fn lanes<'a>(app: &'a App, look: &Look, projects: &[Project], room: f32) -> Element<'a, Msg> {
    let sessions: Vec<Session> = sidebar::sessions(app)
        .into_iter()
        .filter(|s| shown(app, s))
        .filter(|s| app.awake(s.pane))
        .collect();
    let inner = room - 2.0 * ui::tokens::SP2;
    let width = ((inner - 3.0 * COLUMN_GAP) / 4.0).max(COLUMN_MIN).floor();
    let mut lanes = row![].spacing(COLUMN_GAP).height(Length::Fill);
    for lane in Lane::ALL {
        let mine: Vec<&Session> = sessions
            .iter()
            .filter(|s| column_of(s.state) == lane)
            .collect();
        let element = one(app, look, projects, lane, &mine, width);
        lanes = lanes.push(container(element).width(Length::Fixed(width)));
    }
    if 4.0 * width + 3.0 * COLUMN_GAP > inner + 0.5 {
        ui::sessions::sideways(look, container(lanes).padding(Padding::ZERO.bottom(10.0)))
    } else {
        lanes.into()
    }
}

fn one<'a>(
    app: &'a App,
    look: &Look,
    projects: &[Project],
    lane: Lane,
    mine: &[&Session],
    width: f32,
) -> Element<'a, Msg> {
    let closing = lane == Lane::Reviewed && !mine.is_empty();
    let mut head = row![ui::line(look, Role::SectionTitle, Ink::Text, lane.label())]
        .spacing(if width < HEAD_ROOMY {
            ui::tokens::SP1
        } else {
            ui::tokens::SP2
        })
        .align_y(Alignment::Center);
    // A narrow column keeps the button's words whole and gives up the count beside it.
    if !closing || width >= HEAD_ROOMY {
        head = head.push(ui::chip(look, ui::Tone::Muted, mine.len().to_string()));
    }
    head = head.push(Space::new().width(Length::Fill));
    if closing {
        let ids = mine.iter().map(|s| s.id).collect();
        let close = ui::btn(look, Kind::Ghost, "Close all…")
            .size(ui::Size::Xs)
            .on_press(send(SessionsMsg::AskClose(ids)));
        head = head.push(close);
    }
    let mut cards = Column::new().spacing(ui::tokens::SP2);
    if mine.is_empty() {
        cards = cards.push(empty(look, lane));
    }
    for session in mine {
        cards = cards.push(card::card(app, look, projects, lane, session, width));
    }
    if matches!(lane, Lane::Reviewed) || (lane == Lane::Working && mine.is_empty()) {
        let new = ui::btn(look, Kind::Ghost, "New session")
            .size(ui::Size::Sm)
            .on_press(Msg::ToggleNew);
        cards = cards.push(container(new).center_x(Length::Fill));
    }
    let body =
        container(ui::scroll(look, container(cards).padding(ui::tokens::SP2))).height(Length::Fill);
    let head = container(head)
        .height(Length::Fixed(30.0))
        .padding(if width < HEAD_ROOMY {
            Padding::ZERO.left(ui::tokens::SP2).right(ui::tokens::SP1)
        } else {
            Padding::from([0.0, ui::tokens::SP3])
        })
        .align_y(Alignment::Center);
    let lit = lane == Lane::Reviewed && app.sessions.drag.is_some() && app.sessions.over_reviewed;
    let tray = ui::sessions::column_tray(look, lit, column![head, body]);
    if lane == Lane::Reviewed {
        ui::drag::drag(tray)
            .target(|over| send(SessionsMsg::OverReviewed(over)))
            .into()
    } else {
        tray
    }
}

fn empty<'a>(look: &Look, lane: Lane) -> Element<'a, Msg> {
    let (title, hint) = lane.empty();
    let words = column![
        ui::tc(look, Role::Label, Ink::Text2, title)
            .width(Length::Fill)
            .center(),
        ui::tc(look, Role::Secondary, Ink::Text3, hint)
            .width(Length::Fill)
            .center(),
    ]
    .spacing(ui::tokens::SP1);
    ui::sessions::column_hint(look, words)
}

/// The session open beside the board: its live terminal and a reply box.
fn peeked<'a>(app: &'a App, i: usize, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let Some(pane) = app.panes.get(i) else {
        return Space::new().into();
    };
    let session = pane.snapshot.session.0;
    let open = ui::btn(&look, Kind::Default, "Open in grid")
        .size(ui::Size::Sm)
        .on_press(send(SessionsMsg::PeekInGrid(session)));
    let close = ui::icon_btn(
        &look,
        icons::CLOSE,
        "Close peek",
        IconSize::Md,
        false,
        Some(send(SessionsMsg::ClosePeek)),
    );
    let name = ui::fit_width(&pane.name, app.peek_width() - 190.0, Role::CardTitle, None);
    let head = row![
        crate::view::pane_head::mark_box(&look, app, pane.kind),
        ui::line(&look, Role::CardTitle, Ink::Text, name),
        Space::new().width(Length::Fill),
        open,
        close
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let reply = ui::field(
        &look,
        format!("Reply to {}…", pane.kind.label()),
        app.sessions.reply.clone(),
    )
    .on_input(|v| send(SessionsMsg::Reply(v)))
    .on_submit(send(SessionsMsg::SendReply));
    let go = ui::btn(&look, Kind::Primary, "Send").on_press(send(SessionsMsg::SendReply));
    let foot = row![reply, go]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    let terminal = crate::view::pane_body(app, pane, i, p);
    let mut card = column![
        container(head)
            .height(Length::Fixed(PEEK_HEAD))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .align_y(Alignment::Center),
        ui::seam(&look),
        container(terminal).height(Length::Fill).clip(true),
    ];
    // A chat has its own message box.
    if !app.chat.shown(pane.snapshot.session) {
        card = card.push(ui::seam(&look)).push(
            container(foot)
                .height(Length::Fixed(PEEK_REPLY - 2.0))
                .padding(Padding::from([0.0, ui::tokens::SP2]))
                .align_y(Alignment::Center),
        );
    }
    ui::sessions::plain_card(&look, card)
}
