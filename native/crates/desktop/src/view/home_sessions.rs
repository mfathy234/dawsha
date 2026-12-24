//! Session cards shown on the Home board.

use super::*;
use crate::home::{group_cards, one_per_session, CardState, SessionCard};
use crate::home_peek::{preview_lines, reading_tail, READ_ROWS};
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, row, Column};

use super::super::home_marks::agent_mark;

/// Where a row's title starts.
const INSET: f32 = 56.0;

pub(super) fn session_groups(app: &App) -> CardGroups {
    let listed: Vec<_> = app
        .panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some() && pane.mine.snooze.is_none())
        .collect();
    let ids: Vec<_> = listed
        .iter()
        .map(|(_, pane)| (pane.agent_session.as_deref(), !pane.ended()))
        .collect();
    let cards = listed
        .into_iter()
        .zip(one_per_session(&ids))
        .filter(|(_, kept)| *kept)
        .map(|((index, pane), _)| SessionCard {
            pane: index,
            title: pane.name.clone(),
            agent: pane.kind.label(),
            state: app.card_state(pane),
        })
        .collect();
    group_cards(cards)
}

pub(super) fn sessions_tools(p: Palette) -> Vec<Element<'static, Msg>> {
    vec![ui::btn(&Look::new(p), ui::Kind::Ghost, "New")
        .icon(ui::icons::PLUS)
        .size(ui::Size::Sm)
        .on_press(Msg::ToggleNew)
        .into()]
}

pub(super) fn sessions_body(app: &App, groups: &CardGroups, p: Palette) -> Element<'static, Msg> {
    let theme = app.settings.theme;
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if groups.is_empty() {
        body = body.push(ui::empty_line(&look, "No sessions open.")).push(
            ui::btn(&look, ui::Kind::Primary, "Start a session")
                .size(ui::Size::Sm)
                .on_press(Msg::ToggleNew),
        );
    }
    for state in [
        CardState::Needs,
        CardState::Working,
        CardState::Idle,
        CardState::Done,
    ] {
        let cards = groups.group(state);
        if cards.is_empty() {
            continue;
        }
        let mut list = Column::new().spacing(2);
        for card in cards {
            let kind = app.panes.get(card.pane).map(|pane| pane.kind);
            let todo = app
                .panes
                .get(card.pane)
                .and_then(|pane| app.todo_feed.get(&pane.snapshot.session))
                .map(crate::app::todo_feed::progress_line);
            let peek = peek_lines(app, card, state);
            let folder = app
                .panes
                .get(card.pane)
                .and_then(|pane| pane.launch.as_ref())
                .map(|launch| crate::recent::label(&launch.cwd));
            list = list.push(session_button(kind, theme, card, folder, todo, &peek, p));
        }
        body = body.push(list);
    }
    body.into()
}

/// The last lines a working session printed, shown under its card; other cards show none.
fn peek_lines(app: &App, card: &SessionCard, state: CardState) -> Vec<String> {
    if state != CardState::Working {
        return Vec::new();
    }
    app.panes.get(card.pane).map_or_else(Vec::new, |pane| {
        preview_lines(&reading_tail(pane, READ_ROWS))
    })
}

fn session_button(
    kind: Option<crate::pane::Kind>,
    theme: crate::settings::Theme,
    card: &SessionCard,
    folder: Option<String>,
    todo: Option<String>,
    peek: &[String],
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let ink = match card.state {
        CardState::Needs => Ink::Needs,
        CardState::Working => Ink::Working,
        CardState::Done => Ink::Done,
        CardState::Idle => Ink::Text3,
    };
    let secondary = match (folder, todo) {
        (Some(folder), Some(line)) => format!("{folder} · {line}"),
        (folder, line) => folder.or(line).unwrap_or_else(|| card.agent.to_string()),
    };
    let mut lead = row![ui::inventory::status_dot(&look, ink, false)]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if let Some(kind) = kind {
        lead = lead.push(agent_mark(&look, kind, theme));
    }
    let row = ui::list_row(&look, card.title.clone())
        .lead(ui::Lead::Element(lead.into()))
        .secondary(secondary)
        .meta(card.state.label())
        .on_press(Msg::HomeOpen(card.pane));
    let mut item = column![row].spacing(2);
    for line in peek {
        item = item.push(
            iced::widget::container(ui::line(&look, Role::MonoSm, Ink::Text3, line.clone()))
                .padding(iced::Padding {
                    left: INSET,
                    ..iced::Padding::ZERO
                }),
        );
    }
    item.into()
}
