//! The Timeline tab: what the session did, newest at the bottom, with the time in each state, the
//! insights, filters, a search of this session or all of them, and replay.

#[path = "session_timeline_search.rs"]
mod search;
#[path = "session_timeline_summary.rs"]
mod summary;

use crate::app::session_timeline::{clock, match_id, Filter, TimelineMsg, SHOWN};
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, Size};
use dawsha_timeline::timeline::{relative_path, search_events, TimelineEvent, TimelineKind};
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Alignment, Element, Length};

fn send(message: TimelineMsg) -> Msg {
    Msg::Timeline(message)
}

const DIALOG_WIDTH: f32 = 900.0;
const DIALOG_HEIGHT: f32 = 640.0;

/// "Search all sessions": the Timeline's search of every saved session, over the window.
pub(super) fn search_dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    if !app.panel.timeline.everywhere.dialog {
        return None;
    }
    let look = Look::new(p);
    let close = send(TimelineMsg::Dialog(false));
    let field = ui::palette::search_input(
        &look,
        "Search every past session",
        &app.panel.timeline.search,
        crate::app::session_timeline::search_id(),
        |text| send(TimelineMsg::Search(text)),
    );
    let head = row![
        ui::icon_ink(&look, icons::SEARCH, ui::tokens::ICON_MD, Ink::Text3),
        ui::on_escape(field, close.clone()),
        ui::icon_btn(
            &look,
            icons::CLOSE,
            "Close (Esc)",
            IconSize::Md,
            false,
            Some(close.clone())
        ),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center)
    .padding([ui::tokens::SP2, ui::tokens::SP4]);
    let results = container(search::results(app, &look)).padding(ui::tokens::SP4);
    let height = DIALOG_HEIGHT.min(app.window.height - 120.0).max(240.0);
    let body =
        column![head, ui::seam(&look), ui::scroll(&look, results)].height(Length::Fixed(height));
    let width = DIALOG_WIDTH.min(app.window.width - 2.0 * ui::tokens::SP4);
    let panel =
        crate::ui::focus::layer(iced::widget::opaque(ui::palette::panel(&look, width, body)));
    let placed = container(panel)
        .center_x(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding::ZERO.top(72.0));
    Some(ui::modal(&look, Space::new(), placed, close))
}

/// The folder the listed session works in, so paths are shown from it.
fn folder(app: &App) -> String {
    match &app.panel.timeline.past {
        Some(past) => past.folder.clone(),
        None => app
            .panes
            .get(app.focused)
            .and_then(|pane| pane.launch.as_ref())
            .map(|launch| launch.cwd.clone())
            .unwrap_or_default(),
    }
}

/// The state a state row stands for, by its word.
fn state_of(event: &TimelineEvent) -> Option<State> {
    let all = [
        State::Needs,
        State::Done,
        State::Working,
        State::Idle,
        State::Exited,
    ];
    all.into_iter()
        .find(|state| event.kind == TimelineKind::State && state.label() == event.text)
}

fn event_row<'a>(
    look: &Look,
    event: &TimelineEvent,
    folder: &str,
    query: &str,
    current: bool,
) -> Element<'a, Msg> {
    let (icon, ink) = match event.kind {
        TimelineKind::Prompt => (icons::CHEVRON_RIGHT, Ink::Accent),
        TimelineKind::Reply => (icons::INFO, Ink::Text2),
        TimelineKind::Read => (icons::FILE, Ink::Text3),
        TimelineKind::Edit => (icons::DIFF, Ink::Text2),
        TimelineKind::Command => (icons::TERMINAL, Ink::Text2),
        TimelineKind::Test if event.ok == Some(false) => (icons::CIRCLE_ALERT, Ink::Danger),
        TimelineKind::Test => (icons::CIRCLE_CHECK, Ink::Done),
        TimelineKind::Error => (icons::CIRCLE_ALERT, Ink::Danger),
        TimelineKind::Approval => (icons::CIRCLE_CHECK, Ink::Needs),
        TimelineKind::State => (icons::INFO, Ink::Text3),
    };
    let mark: Element<'a, Msg> = match state_of(event) {
        Some(state) => ui::state_mark(look, state, false, None),
        None => ui::icon_ink(look, icon, ui::tokens::ICON_MD, ink),
    };
    let edited = event
        .path
        .as_deref()
        .filter(|_| event.kind == TimelineKind::Edit);
    let words = edited.map_or_else(|| event.text.clone(), |path| relative_path(path, folder));
    let mut under =
        row![ui::line(look, Role::Caption, Ink::Text3, clock(event.at))].spacing(ui::tokens::SP2);
    if edited.is_some() {
        under = under
            .push(ui::line(
                look,
                Role::Caption,
                Ink::Done,
                format!("+{}", event.added.unwrap_or(0)),
            ))
            .push(ui::line(
                look,
                Role::Caption,
                Ink::Danger,
                format!("−{}", event.removed.unwrap_or(0)),
            ));
    }
    let content = row![
        mark,
        column![
            ui::found_text(look, Role::Body, Ink::Text, &words, query),
            under,
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2);
    let row: Element<'a, Msg> = match edited {
        Some(path) => ui::press_row(
            look,
            content,
            current,
            send(TimelineMsg::Edit(path.to_owned())),
        ),
        None if current => ui::tile(look, ui::Tile::Well, content)
            .width(Length::Fill)
            .into(),
        None => container(content).padding(ui::tokens::SP1).into(),
    };
    if current {
        container(row).id(match_id()).width(Length::Fill).into()
    } else {
        row
    }
}

fn chips<'a, T: PartialEq + Copy + 'a>(
    look: &Look,
    items: &[(T, &'static str)],
    selected: T,
    message: impl Fn(T) -> TimelineMsg,
) -> Row<'a, Msg> {
    Row::with_children(items.iter().map(|&(value, label)| {
        let kind = if value == selected {
            Kind::Default
        } else {
            Kind::Ghost
        };
        ui::btn(look, kind, label)
            .size(Size::Sm)
            .on_press(send(message(value)))
            .into()
    }))
    .spacing(ui::tokens::SP_H)
}

fn search_row<'a>(app: &'a App, look: &Look, hits: usize) -> Element<'a, Msg> {
    let state = &app.panel.timeline;
    let hint = if state.all {
        "Search every session"
    } else {
        "Search prompts, files and commands"
    };
    let field = ui::field(look, hint, state.search.clone())
        .on_input(|text| send(TimelineMsg::Search(text)))
        .on_submit(send(TimelineMsg::Submit));
    let mut line = row![field]
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center);
    if !state.all && !state.search.trim().is_empty() {
        let count = if hits == 0 {
            "No matches".to_owned()
        } else {
            format!("{} of {hits}", state.match_at.min(hits - 1) + 1)
        };
        line = line.push(ui::line(look, Role::Caption, Ink::Text3, count));
        for (icon, label, forward) in [
            (icons::CHEVRON_UP, "Previous match (Shift+Enter)", false),
            (icons::CHEVRON_DOWN, "Next match (Enter)", true),
        ] {
            line = line.push(ui::icon_btn(
                look,
                icon,
                label,
                IconSize::Sm,
                false,
                (hits > 0).then(|| send(TimelineMsg::Step(forward))),
            ));
        }
    }
    line.into()
}

fn events<'a>(app: &'a App, look: &Look, shown: &[TimelineEvent]) -> Column<'a, Msg> {
    let state = &app.panel.timeline;
    let mut list = Column::new().spacing(ui::tokens::SP2);
    if shown.is_empty() {
        let words = if !state.events.is_empty() {
            "No events match."
        } else if state.past.is_some() {
            "Loading the session log…"
        } else {
            "Nothing yet. It fills in after your first message."
        };
        return list.push(ui::empty_line(look, words));
    }
    let current = state.current(shown);
    // The match being stood on stays listed even when it is older than the newest events.
    let limit = SHOWN.saturating_mul(state.earlier + 1);
    let start = shown
        .len()
        .saturating_sub(limit)
        .min(current.unwrap_or(usize::MAX));
    if start > 0 {
        list = list.push(
            ui::btn(
                look,
                Kind::Default,
                format!("Show earlier events ({start})"),
            )
            .size(Size::Sm)
            .on_press(send(TimelineMsg::Earlier)),
        );
    }
    let folder = folder(app);
    for (index, event) in shown.iter().enumerate().skip(start) {
        list = list.push(event_row(
            look,
            event,
            &folder,
            &state.search,
            current == Some(index),
        ));
    }
    list
}

pub(super) fn timeline_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.timeline;
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(past) = &state.past {
        body = body.push(
            column![
                ui::tc(
                    &look,
                    Role::Label,
                    Ink::Text,
                    format!("Past session: {}", ui::isolate(&past.title))
                )
                .width(Length::Fill),
                row![
                    ui::btn(&look, Kind::Default, "Back to results")
                        .size(Size::Sm)
                        .on_press(send(TimelineMsg::LeavePast)),
                    Space::new().width(Length::Fill),
                    ui::btn(&look, Kind::Primary, "Resume session")
                        .size(Size::Sm)
                        .on_press(send(TimelineMsg::ResumePast)),
                ],
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    let shown = state.shown();
    if !state.all {
        body = body.push(summary::head(app, &look));
        if state.past.is_none() {
            if let Some(bar) = summary::bar(app, &look) {
                body = body.push(bar);
            }
        }
    }
    let filters: Vec<(Filter, &'static str)> = Filter::ALL
        .into_iter()
        .filter(|(filter, _)| !state.all || *filter != Filter::Approvals)
        .collect();
    body = body.push(chips(&look, &filters, state.filter, TimelineMsg::Filter).wrap());
    body = body.push(chips(
        &look,
        &[(false, "This session"), (true, "All sessions")],
        state.all,
        TimelineMsg::Scope,
    ));
    let hits = search_events(&shown, &state.search).len();
    body = body.push(search_row(app, &look, hits));
    if state.all {
        return body.push(search::results(app, &look)).into();
    }
    if let Some(insights) = summary::insights(app, &look, &folder(app)) {
        body = body.push(insights);
    }
    body = body.push(events(app, &look, &shown));
    let export = ui::btn(&look, Kind::Default, "Export as Markdown")
        .size(Size::Sm)
        .on_press_maybe((!shown.is_empty()).then(|| send(TimelineMsg::Export)));
    body.push(export).into()
}
