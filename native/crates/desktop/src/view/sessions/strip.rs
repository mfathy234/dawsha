//! The session tabs over one maximised session or the Side panel layout (Dawsha 1's session tabs).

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

/// Room for a whole name of six short words.
const WIDEST: f32 = 300.0;
/// Room for the mark, a state dot and about eight letters of the name.
const NARROWEST: f32 = 132.0;
/// The selected tab's least width: it has the close button too.
const SELECTED: f32 = 160.0;
const GAP: f32 = 2.0;
/// The state dot's width.
const DOT: f32 = 8.0;
/// The room the "+N" button takes.
const MORE: f32 = 48.0;

/// Which tabs fit in `room`, always with the selected one among them.
fn shown(count: usize, selected: usize, room: f32) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }
    let room = room - (SELECTED - NARROWEST);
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

/// The tabs of a strip `room` wide and their widths.
struct Tabs {
    shown: Vec<usize>,
    hidden: usize,
    /// The open tab's width, and the others'.
    front: f32,
    rest: f32,
}

fn tabs(app: &App, room: f32) -> Tabs {
    let order = order(app);
    let selected = order.iter().position(|&i| i == app.focused).unwrap_or(0);
    let tabs: Vec<usize> = shown(order.len(), selected, room)
        .into_iter()
        .filter_map(|at| order.get(at).copied())
        .collect();
    let hidden = order.len() - tabs.len();
    let count = tabs.len().max(1) as f32;
    let space = room - if hidden > 0 { MORE } else { 0.0 } - GAP * (count - 1.0);
    let even = (space / count).clamp(NARROWEST.min(space), WIDEST);
    let (front, rest) = if even < SELECTED && count > 1.0 {
        let front = SELECTED.min(space);
        (front, ((space - front) / (count - 1.0)).clamp(0.0, WIDEST))
    } else {
        (even, even)
    };
    Tabs {
        shown: tabs,
        hidden,
        front,
        rest,
    }
}

/// The strip's room over a pane `width` wide: in the Sidebar frame the usage rings stand beside it.
pub(in crate::view) fn room(app: &App, width: f32) -> f32 {
    let held = if app.settings.appearance.framed() {
        crate::view::top_bar::rings_room(app)
    } else {
        0.0
    };
    (width - held).max(1.0)
}

/// Whether the open tab runs straight down into the first and the last corner of the pane `width` wide.
pub(in crate::view) fn joins(app: &App, width: f32) -> (bool, bool) {
    let tabs = tabs(app, room(app, width));
    let Some(at) = tabs.shown.iter().position(|&i| i == app.focused) else {
        return (false, false);
    };
    let end = at as f32 * (tabs.rest + GAP) + tabs.front;
    (at == 0, end > width - ui::tokens::R_CARD)
}

/// Whether a quiet ring goes round the open tab and its session: in the Lantern family some rows of tabs are nearly the
/// colour of the session.
pub(in crate::view) fn ringed(app: &App) -> bool {
    app.settings.theme.is_lantern() && !app.settings.appearance.quiet()
}

/// The line round the open tab, on the themes that draw one, over a session in a grid area `width` wide.
pub(in crate::view) fn open<'a>(app: &'a App, look: &Look, width: f32) -> Element<'a, Msg> {
    let tabs = tabs(app, width);
    let at = tabs.shown.iter().position(|&i| i == app.focused);
    let (Some(at), Some(pane)) = (at, app.panes.get(app.focused)) else {
        return iced::widget::Space::new().into();
    };
    if !look.paper() && !ringed(app) {
        return iced::widget::Space::new().into();
    }
    let waits = pane.ended() || crate::view::pane_head::state_of(app, pane) == State::Needs;
    let dim = crate::app::background::shown_dim(app);
    let tab = ui::paper::OpenTab {
        left: at as f32 * (tabs.rest + GAP),
        width: tabs.front,
        height: ui::tokens::H_XL,
        radius: ui::tokens::R_TAB,
        ground: if look.pixel() {
            look.p.surface
        } else {
            ui::pane::ground(look, app.settings.appearance.quiet(), dim)
        },
        ink: match (waits, look.paper()) {
            (true, true) => look.needs_ink,
            (true, false) => look.needs_ring,
            (false, true) => look.edge().0,
            (false, false) => look.ring,
        },
    };
    ui::paper::open_tab(look, tab)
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
    // The open tab of Front page is printed white on black.
    let own = if selected && look.news() {
        look.reversed()
    } else {
        *look
    };
    let slanted = ui::fonts::slanted().filter(|_| !selected);
    let state = crate::view::pane_head::state_of(app, pane);
    let close = (selected && width >= SELECTED).then(|| {
        ui::icon_btn(
            &own,
            icons::CLOSE_SMALL,
            "Close pane",
            IconSize::Sm,
            false,
            Some(Msg::Tabs(TabsMsg::AskClosePane(pane.snapshot.session.0))),
        )
    });
    let ink = if selected { Ink::Text } else { Ink::Text2 };
    let (mark, mark_width) = crate::view::pane_head::session_mark(look, app, pane);
    let mut face = row![].spacing(ui::tokens::SP2).align_y(Alignment::Center);
    let mut mark_width = mark_width;
    if selected && look.pixel() {
        face = face.push(ui::paper::arrow(look.accent_ink));
        mark_width += ui::paper::ARROW + ui::tokens::SP2;
    }
    face = face.push(mark);
    let closing = if close.is_some() { 28.0 } else { 0.0 };
    let shown_name = app.shown_name(pane);
    let start: String = shown_name.chars().take(8).collect();
    let start = if start == shown_name {
        start
    } else {
        format!("{start}…")
    };
    let least = ui::text_width(&start, Role::Label, slanted);
    let mut room = width - 36.0 - mark_width - closing;
    // The open session's header says its state.
    let word = (state != State::Idle && !selected).then(|| state.label());
    let word_width = word.map(|w| ui::text_width(w, Role::Caption, None) + ui::tokens::SP2);
    let worded = word_width.is_some_and(|w| room - w >= least);
    room -= match word_width {
        Some(w) if worded => w,
        Some(_) => DOT + ui::tokens::SP2,
        None => 0.0,
    };
    let plan = app
        .todo_feed
        .get(&pane.snapshot.session)
        .filter(|todo| todo.total > 0)
        .map(|todo| format!("{}/{}", todo.done, todo.total))
        .map(|words| {
            let width = ui::text_width(&words, Role::Caption, None) + ui::tokens::SP2;
            (words, width)
        })
        .filter(|(_, width)| room - width >= least);
    room -= plan.as_ref().map_or(0.0, |(_, width)| *width);
    let name = ui::fit_width(&shown_name, room.max(16.0), Role::Label, slanted);
    let words = ui::line(&own, Role::Label, ink, name.clone());
    face = face.push(match slanted.and_then(|_| ui::fonts::slanted_for(&name)) {
        Some(font) => words.font(font),
        None => words,
    });
    if let Some(word) = word {
        let of = pane.snapshot.session.0;
        face = face.push(if worded {
            let ink = look.ink(state_ink(state));
            let tones = ui::shade::Tones {
                ink,
                fill: ink.scale_alpha(0.0),
            };
            let word = ui::plain(Role::Caption, word);
            ui::shade::shade(word, of, tones, 0.0, 0.0)
        } else {
            ui::pane::state_dot(look, state, Some(of))
        });
    }
    if let Some((plan, _)) = plan {
        face = face.push(ui::line(look, Role::Caption, Ink::Text3, plan));
    }
    let ground = selected.then(|| {
        let dim = crate::app::background::shown_dim(app);
        ui::pane::ground(look, app.settings.appearance.quiet(), dim)
    });
    let press = Msg::Focus(i);
    let tab = ui::sessions::strip_tab(look, ground, width, face.into(), close, press);
    let number = crate::app::tabs::number(app, i);
    let key = if number <= 9 {
        crate::shortcuts::shown(&format!(" · Ctrl+{number}"))
    } else {
        String::new()
    };
    Some(ui::tip_on(look, tab, format!("{shown_name}{key}")))
}

/// The strip, `room` wide.
pub(in crate::view) fn strip<'a>(app: &'a App, p: Palette, room: f32) -> Element<'a, Msg> {
    let look = Look::new(p);
    let Tabs {
        shown: tabs,
        hidden,
        front,
        rest,
    } = tabs(app, room);
    let mut strip = row![].spacing(GAP).align_y(Alignment::Center);
    for i in &tabs {
        let width = if *i == app.focused { front } else { rest };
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
        .height(Length::Fixed(ui::tokens::H_XL))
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
                        "\u{200E}{} · {}",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use dawsha_core::ids::SessionId;
    use dawsha_core::message::Message;
    use dawsha_core::snapshot::{Cursor, Snapshot};

    #[test]
    fn a_session_after_a_chats_hidden_agent_keeps_its_tab() {
        let mut app = App::new(None, String::new(), Settings::default());
        for session in 1..=3 {
            let snapshot = Snapshot {
                session: SessionId(session),
                generation: 1,
                seq: 0,
                cols: 80,
                rows: 24,
                lines: Vec::new(),
                styles: Vec::new(),
                cursor: Cursor { row: 0, col: 0 },
            };
            crate::app::apply(&mut app, Message::Snapshot(snapshot));
        }
        assert_eq!(app.panes.len(), 3);
        app.panes[1].aside = true;
        app.panes[1].behind = true;
        let look = Look::new(crate::theme::lantern::palette_of(&app.settings));
        assert_eq!(tabs(&app, 1200.0).shown, [0, 2]);
        assert!(tab(&app, &look, 2, WIDEST).is_some());
    }
}
