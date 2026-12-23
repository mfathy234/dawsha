//! Session cards shown on the Home board.

use super::*;
use crate::home::{card_state, group_cards, CardState, SessionCard};
use crate::home_peek::preview_lines;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, Column};

use super::super::home_marks::agent_mark;

/// Under this width a session row has no room for its state beside the name.
const NARROW: f32 = 300.0;
/// Where a row's title starts.
const INSET: f32 = 40.0;

pub(super) fn session_groups(app: &App) -> CardGroups {
    let cards = app
        .panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some() && pane.mine.snooze.is_none())
        .map(|(index, pane)| SessionCard {
            pane: index,
            title: pane.name.clone(),
            agent: pane.kind.label(),
            state: card_state(pane.activity, pane.ended()),
        })
        .collect();
    group_cards(cards)
}

pub(super) fn sessions_body(app: &App, groups: &CardGroups, p: Palette) -> Element<'static, Msg> {
    let theme = app.settings.theme;
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if groups.is_empty() {
        body = body.push(ui::empty_line(
            &look,
            "No agent sessions open. Start one with New session.",
        ));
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
        let mut list = Column::new().spacing(2).push(ui::group_header(
            &look,
            state.label(),
            vec![ui::counter(
                &look,
                ui::Tone::Neutral,
                cards.len().to_string(),
            )],
        ));
        for card in cards {
            let kind = app.panes.get(card.pane).map(|pane| pane.kind);
            let todo = app
                .panes
                .get(card.pane)
                .and_then(|pane| app.todo_feed.get(&pane.snapshot.session))
                .map(crate::app::todo_feed::progress_line);
            let peek = peek_lines(app, card, state);
            list = list.push(session_button(kind, theme, card, todo, &peek, p));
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
    app.panes
        .get(card.pane)
        .map_or_else(Vec::new, |pane| preview_lines(&pane.reading_lines()))
}

fn session_button(
    kind: Option<crate::pane::Kind>,
    theme: crate::settings::Theme,
    card: &SessionCard,
    todo: Option<String>,
    peek: &[String],
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let tone = match card.state {
        CardState::Needs => ui::Tone::Needs,
        CardState::Working => ui::Tone::Accent,
        CardState::Done => ui::Tone::Done,
        CardState::Idle => ui::Tone::Muted,
    };
    let secondary = todo.map_or_else(
        || card.agent.to_string(),
        |line| format!("{} · {line}", card.agent),
    );
    let (title, pane, label) = (card.title.clone(), card.pane, card.state.label());
    // A narrow card gives the name the whole row and puts the state under it.
    let row = iced::widget::responsive(move |size| {
        let chip = ui::chip(&look, tone, label).size(ui::ChipSize::Sm);
        let mut row = ui::list_row(&look, title.clone())
            .secondary(secondary.clone())
            .on_press(Msg::HomeOpen(pane));
        if let Some(kind) = kind {
            row = row.lead(ui::Lead::Element(agent_mark(&look, kind, theme)));
        }
        if size.width >= NARROW {
            return row.trailing(chip).into();
        }
        column![
            row,
            iced::widget::container(chip).padding(iced::Padding {
                left: INSET,
                ..iced::Padding::ZERO
            })
        ]
        .into()
    })
    .height(iced::Length::Shrink);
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
