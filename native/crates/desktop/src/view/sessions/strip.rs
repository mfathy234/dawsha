//! The session tabs over one maximised session or the Side panel layout (Electron's session tabs).

use super::send;
use crate::app::sessions::SessionsMsg;
use crate::app::sidebar;
use crate::app::tabs::TabsMsg;
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Ink, Look, Role};
use iced::widget::{container, row};
use iced::{Alignment, Element, Length, Padding};

const WIDEST: f32 = 220.0;
const NARROWEST: f32 = 96.0;
const GAP: f32 = 2.0;
/// The room the "+N" button takes.
const MORE: f32 = 48.0;

/// Which tabs fit in `room`, always with the selected one among them.
fn shown(count: usize, selected: usize, room: f32) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }
    if count as f32 * (NARROWEST + GAP) <= room {
        return (0..count).collect();
    }
    let fit = (((room - MORE) / (NARROWEST + GAP)) as usize).clamp(1, count);
    let mut tabs: Vec<usize> = (0..fit).collect();
    if selected >= fit {
        if let Some(last) = tabs.last_mut() {
            *last = selected;
        }
    }
    tabs
}

/// The sessions with a tab: pinned ones first, snoozed ones none.
fn order(app: &App) -> Vec<usize> {
    let (pinned, others): (Vec<usize>, Vec<usize>) = (0..app.panes.len())
        .filter(|&i| app.awake(i) && !app.panes[i].behind)
        .partition(|&i| app.panes[i].mine.starred);
    [pinned, others].concat()
}

fn state_ink(state: State) -> Ink {
    match state {
        State::Needs => Ink::Needs,
        State::Working => Ink::Working,
        State::Done => Ink::Done,
        State::Idle | State::Exited => Ink::Text3,
    }
}

fn tab<'a>(app: &'a App, look: &Look, i: usize, width: f32) -> Option<Element<'a, Msg>> {
    let pane = app.panes.get(i)?;
    let selected = i == app.focused;
    let state = sidebar::sessions(app).get(i).map(|s| s.state)?;
    let close = (selected && width > NARROWEST + 24.0).then(|| {
        ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Close pane",
            IconSize::Sm,
            false,
            Some(Msg::Tabs(TabsMsg::AskClosePane(pane.snapshot.session.0))),
        )
    });
    let word = match state {
        State::Idle => None,
        _ if width < 160.0 => None,
        state => Some(state.label()),
    };
    let ink = if selected { Ink::Text } else { Ink::Text2 };
    let (mark, mark_width) = crate::view::pane_head::session_mark(look, app, pane, Ink::Accent);
    let mut face = row![
        ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            crate::app::tabs::number(app, i).to_string()
        ),
        mark,
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Alignment::Center);
    let plan = app
        .todo_feed
        .get(&pane.snapshot.session)
        .filter(|todo| todo.total > 0 && width >= 190.0)
        .map(|todo| format!("{}/{}", todo.done, todo.total));
    let closing = if close.is_some() { 28.0 } else { 0.0 };
    let used = 38.0
        + mark_width
        + closing
        + word.map_or(0.0, |w| {
            ui::text_width(w, Role::Caption, None) + ui::tokens::SP1
        })
        + plan.as_ref().map_or(0.0, |_| 30.0);
    let room = (width - used).max(16.0);
    let name = ui::fit_width(&pane.name, room, Role::Label, None);
    face = face.push(ui::line(look, Role::Label, ink, name));
    if let Some(word) = word {
        face = face.push(ui::line(look, Role::Caption, state_ink(state), word));
    }
    if let Some(plan) = plan {
        face = face.push(ui::line(look, Role::Caption, Ink::Text3, plan));
    }
    let press = Msg::Focus(i);
    Some(ui::sessions::strip_tab(
        look,
        selected,
        width,
        face.into(),
        close,
        press,
    ))
}

/// The strip, `room` wide.
pub(in crate::view) fn strip<'a>(app: &'a App, p: Palette, room: f32) -> Element<'a, Msg> {
    let look = Look::new(p);
    let order = order(app);
    let selected = order.iter().position(|&i| i == app.focused).unwrap_or(0);
    let tabs: Vec<usize> = shown(order.len(), selected, room)
        .into_iter()
        .filter_map(|at| order.get(at).copied())
        .collect();
    let hidden = order.len() - tabs.len();
    let space = room - if hidden > 0 { MORE } else { 0.0 };
    let width = (space / tabs.len().max(1) as f32 - GAP).clamp(NARROWEST.min(space), WIDEST);
    let mut strip = row![].spacing(GAP).align_y(Alignment::Center);
    for i in &tabs {
        if let Some(tab) = tab(app, &look, *i, width) {
            strip = strip.push(tab);
        }
    }
    if hidden > 0 {
        let needs = sidebar::sessions(app)
            .iter()
            .any(|s| s.state == State::Needs && app.awake(s.pane) && !tabs.contains(&s.pane));
        let kind = if needs {
            ui::Kind::Default
        } else {
            ui::Kind::Ghost
        };
        let more = ui::btn(&look, kind, format!("+{hidden}"))
            .size(ui::Size::Sm)
            .on_press(send(SessionsMsg::MoreTabs));
        let tip = if needs {
            format!("{hidden} more sessions, one needs you")
        } else {
            format!("{hidden} more sessions")
        };
        strip = strip.push(ui::tip_on(&look, more, tip));
    }
    container(strip)
        .width(Length::Fill)
        .height(Length::Fixed(36.0))
        .align_y(Alignment::Center)
        .padding(Padding::from([0.0, 0.0]))
        .clip(true)
        .into()
}

/// The list behind "+N".
pub(super) fn more_list<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    sidebar::sessions(app)
        .iter()
        .filter(|session| app.awake(session.pane) && !app.panes[session.pane].behind)
        .map(|session| {
            ui::menu_item(
                look,
                ui::Lead::None,
                ui::fit_text(
                    &format!(
                        "{} · {}",
                        crate::app::tabs::number(app, session.pane),
                        session.title
                    ),
                    34,
                ),
                Some(session.state.label().to_string()),
                session.pane == app.focused,
                Some(send(SessionsMsg::PickTab(session.pane))),
            )
        })
        .collect()
}
